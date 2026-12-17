//! The cards' glass ([`super::ui`]): a card is drawn over the frame with
//! what is under it blurred, instead of being copied over it as an opaque
//! picture.
//!
//! The back buffer comes in the copy-destination state and is left in it.
//! In between, the part of the frame under the card is copied into a
//! texture of ours, the card's premultiplied pixels into another, and one
//! draw into the back buffer, limited to the card's rectangle, lays the
//! card over a blur of the copied frame. A pixel the card does not cover
//! (past its rounded corners) keeps the frame as it was.
//!
//! Anything that fails (no pipeline, no memory for the textures) gives up
//! the glass for the rest of the run, and the cards are copied over the
//! frame as opaque pictures again (`copy::record_prepared`).
//! `LARP_OVERLAY_GLASS=0` (or `off`) never tries it.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const SOURCE: &str = r#"
Texture2D<float4> card : register(t0);
Texture2D<float4> under : register(t1);
SamplerState blur_sampler : register(s0);
cbuffer Params : register(b0) {
    float paper_white_nits;
    uint flags;
    float radius;
    float glass_alpha;
    float2 texel;
};
struct Corner {
    float4 at : SV_Position;
    float2 uv : TEXCOORD0;
};
Corner corner(uint i : SV_VertexID) {
    Corner c;
    c.uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    c.at = float4(c.uv.x * 2.0 - 1.0, 1.0 - c.uv.y * 2.0, 0.0, 1.0);
    return c;
}
float3 linear_to_pq(float3 nits) {
    float3 y = saturate(nits / 10000.0);
    float3 p = pow(y, 0.1593017578125);
    return pow((0.8359375 + 18.8515625 * p) / (1.0 + 18.6875 * p), 78.84375);
}
// The card's (sRGB, display-referred) colour in the back buffer's encoding:
// flags 0 as it is, 1 HDR10 (PQ, BT.2020), 2 scRGB (linear, 1.0 = 80 nits).
float3 encode(float3 srgb) {
    if (flags == 0u) {
        return srgb;
    }
    float3 lin709 = pow(saturate(srgb), 2.2);
    if (flags == 2u) {
        return lin709 * (paper_white_nits / 80.0);
    }
    float3 lin2020 = float3(
        0.6274039 * lin709.r + 0.3292830 * lin709.g + 0.0433131 * lin709.b,
        0.0690973 * lin709.r + 0.9195404 * lin709.g + 0.0113623 * lin709.b,
        0.0163914 * lin709.r + 0.0880133 * lin709.g + 0.8955953 * lin709.b
    );
    return linear_to_pq(lin2020 * paper_white_nits);
}
float4 glass(Corner c) : SV_Target {
    float4 top = card.SampleLevel(blur_sampler, c.uv, 0.0);
    float3 frame = under.SampleLevel(blur_sampler, c.uv, 0.0).rgb;
    // A blur of the frame: rings of taps on a golden-angle spiral.
    float3 sum = frame;
    float weight = 1.0;
    [unroll]
    for (uint i = 1u; i <= 24u; i++) {
        float r = sqrt(float(i) / 24.0) * radius;
        float a = float(i) * 2.39996323;
        float2 at = c.uv + float2(cos(a), sin(a)) * r * texel;
        float w = 1.0 - 0.5 * float(i) / 24.0;
        sum += under.SampleLevel(blur_sampler, at, 0.0).rgb * w;
        weight += w;
    }
    float3 blurred = sum / weight;
    // Inside the card the glass shows the blur; past its rounded edge the
    // frame stays sharp.
    float inside = saturate(top.a / max(glass_alpha, 1e-3));
    float3 back = lerp(frame, blurred, inside);
    float3 straight = top.rgb / max(top.a, 1e-4);
    float3 over = top.a > 0.0 ? encode(straight) * top.a : float3(0.0, 0.0, 0.0);
    return float4(over + back * (1.0 - top.a), 1.0);
}
"#;

/// Views in our heap, used as a ring: two for each card drawn, lasting
/// until its list has run.
const VIEWS: u32 = 64;

struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

/// Set once the glass is given up for the run.
static GIVEN_UP: AtomicBool = AtomicBool::new(false);

fn give_up(why: String) {
    if !GIVEN_UP.swap(true, Ordering::Relaxed) {
        tracing::warn!("overlay: the cards' glass is off for this run, cards are drawn opaque: {why}");
    }
}

/// Whether cards are drawn as glass: unless `LARP_OVERLAY_GLASS` is `0` or
/// `off`, and until something it needs failed.
pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    let on = *ON.get_or_init(|| {
        let value = std::env::var("LARP_OVERLAY_GLASS").unwrap_or_default();
        let off = ["0", "off"].iter().any(|v| value.trim().eq_ignore_ascii_case(v));
        tracing::info!(on = !off, "overlay: card glass (LARP_OVERLAY_GLASS)");
        !off
    });
    on && !GIVEN_UP.load(Ordering::Relaxed)
}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| Pass::new(device).map_err(|e| give_up(format!("its heap or root signature ({e})"))).ok())
        .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 2,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: 0,
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: CONSTANTS },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        // SAFETY: the description points at the live parameters, range and
        // sampler; the blob's bytes are used before it is dropped; plain
        // heap creation and queries.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                made: Mutex::default(),
            })
        }
    }

    /// The pipeline drawing into a target of `format`.
    fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, pipeline)) = made.iter().find(|m| m.0 == format.0) {
            return pipeline.clone();
        }
        let pipeline = self.make(device, format).map_err(|e| give_up(format!("its pipeline for format {} ({e})", format.0))).ok();
        made.push((format.0, pipeline.clone()));
        pipeline
    }

    fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> windows::core::Result<ID3D12PipelineState> {
        use windows::core::s;
        let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
        let ps = crate::host::compile(SOURCE, s!("glass"), s!("ps_5_1"))?;
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blending = D3D12_BLEND_DESC::default();
        blending.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: false.into(),
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_ZERO,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_ZERO,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            // Leave the back buffer's alpha as it is.
            RenderTargetWriteMask: (D3D12_COLOR_WRITE_ENABLE_RED.0 | D3D12_COLOR_WRITE_ENABLE_GREEN.0 | D3D12_COLOR_WRITE_ENABLE_BLUE.0) as u8,
            ..Default::default()
        };
        let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
        targets[0] = format;
        // SAFETY: the description points at live data through the call.
        unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&vs[..]),
                PS: code(&ps[..]),
                BlendState: blending,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: targets,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            device.CreateGraphicsPipelineState(&desc)
        }
    }
}

const CONSTANTS: u32 = 6;

/// A place's textures: the card's pixels and the frame under it, of one
/// size and back buffer format, in the copy-destination state between
/// draws.
struct Textures {
    size: (u32, u32),
    format: i32,
    card: ID3D12Resource,
    under: ID3D12Resource,
}

static TEXTURES: [Mutex<Option<Textures>>; 4] = [const { Mutex::new(None) }; 4];

fn texture(device: &ID3D12Device, (width, height): (u32, u32), format: DXGI_FORMAT) -> windows::core::Result<ID3D12Resource> {
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a committed texture.
    unsafe {
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            D3D12_HEAP_FLAG_NONE,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(width),
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                Flags: D3D12_RESOURCE_FLAG_NONE,
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut made,
        )?;
    }
    made.ok_or_else(windows::core::Error::empty)
}

/// The place's textures for a card of `size` over a back buffer of
/// `format`, made anew when either changed (the old ones are added to
/// `keep`: a list that has not run yet may use them).
fn textures(device: &ID3D12Device, place: usize, size: (u32, u32), format: DXGI_FORMAT, keep: &mut Vec<ID3D12Resource>) -> Option<(ID3D12Resource, ID3D12Resource)> {
    let mut slot = TEXTURES[place].lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_none_or(|t| t.size != size || t.format != format.0) {
        if let Some(old) = slot.take() {
            keep.extend([old.card, old.under]);
        }
        let made = texture(device, size, DXGI_FORMAT_R8G8B8A8_UNORM)
            .and_then(|card| Ok((card, texture(device, size, format)?)));
        match made {
            Ok((card, under)) => *slot = Some(Textures { size, format: format.0, card, under }),
            Err(e) => {
                give_up(format!("its textures ({}x{}, format {}: {e})", size.0, size.1, format.0));
                return None;
            }
        }
    }
    let t = slot.as_ref()?;
    Some((t.card.clone(), t.under.clone()))
}

/// The card's pixels in an upload buffer: premultiplied RGBA8, rows of
/// `footprint`'s pitch.
#[derive(Clone)]
pub(super) struct CardPixels {
    pub(super) buffer: ID3D12Resource,
    pub(super) footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    /// The card's glass alpha, and the blur's radius in the output's pixels.
    pub(super) glass_alpha: f32,
    pub(super) radius: f32,
}

/// Writes `pixels` (premultiplied RGBA8, `width` x `height`) into a new
/// upload buffer.
pub(super) fn upload(host: &crate::host::Host, pixels: &[[u8; 4]], width: u32, height: u32, glass_alpha: f32, radius: f32) -> Option<CardPixels> {
    let pitch = (u64::from(width) * 4).next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
    let (buffer, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(height))?;
    for (y, row) in pixels.chunks_exact(width as usize).enumerate() {
        // SAFETY: the mapped buffer holds `pitch` bytes for each of the rows.
        unsafe {
            std::ptr::copy_nonoverlapping(row.as_ptr().cast::<u8>(), data.add(y * pitch as usize), row.len() * 4);
        }
    }
    let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
        Offset: 0,
        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            Width: width,
            Height: height,
            Depth: 1,
            RowPitch: pitch as u32,
        },
    };
    Some(CardPixels { buffer, footprint, glass_alpha, radius })
}

/// How the shader writes the card's colours into a back buffer of
/// `format`: as they are, as HDR10 or as scRGB.
fn encoding(format: DXGI_FORMAT) -> u32 {
    match format {
        DXGI_FORMAT_R16G16B16A16_FLOAT => 2,
        DXGI_FORMAT_R10G10B10A2_UNORM if crate::hdr::hdr_active() => 1,
        _ => 0,
    }
}

/// Records the card of `pixels` over `back` (in the copy-destination
/// state, `width` x `height` of `format`, and left in it) at `(x, y)`,
/// with the frame under it blurred. The resources the list uses are
/// added to `keep`. False, with nothing recorded, if the glass is off or
/// cannot be drawn: the caller copies the opaque picture instead.
#[allow(clippy::too_many_arguments)]
pub(super) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    place: usize,
    (x, y): (u32, u32),
    pixels: &CardPixels,
    keep: &mut Vec<ID3D12Resource>,
) -> bool {
    if !enabled() {
        return false;
    }
    let Some(pass) = pass(&host.device) else { return false };
    let Some(pipeline) = pass.pipeline(&host.device, format) else { return false };
    let f = pixels.footprint.Footprint;
    let (w, h) = (f.Width, f.Height);
    let Some((card, under)) = textures(&host.device, place, (w, h), format, keep) else { return false };
    let slot = pass.next.fetch_add(1, Ordering::Relaxed) % (VIEWS / 2) * 2;
    let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((slot + at) * pass.step) as usize };
    let view = |format| D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    let location = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(resource) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let from_buffer = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(&pixels.buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: pixels.footprint },
    };
    let under_box = D3D12_BOX { left: x, top: y, front: 0, right: x + w, bottom: y + h, back: 1 };
    let params: [u32; CONSTANTS as usize] = [
        crate::hdr::paper_white().to_bits(),
        encoding(format),
        pixels.radius.to_bits(),
        pixels.glass_alpha.to_bits(),
        (1.0 / w.max(1) as f32).to_bits(),
        (1.0 / h.max(1) as f32).to_bits(),
    ];
    let transition = crate::host::transition;
    let target = host.rtv(0, Some(back), None);
    // SAFETY: an open list; `back` in the copy-destination state and
    // holding the card's rectangle at (x, y); our textures in the
    // copy-destination state; two slots of our heap; the caller keeps what
    // is added to `keep` until the list has run.
    unsafe {
        host.device.CreateShaderResourceView(&card, Some(&view(DXGI_FORMAT_R8G8B8A8_UNORM)), cpu(0));
        crate::shows::wrote(cpu(0), Some(&card), "as the overlay card's pixels");
        host.device.CreateShaderResourceView(&under, Some(&view(format)), cpu(1));
        crate::shows::wrote(cpu(1), Some(&under), "as the frame under the overlay card");
        list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyTextureRegion(&location(&card), 0, 0, 0, &from_buffer, None);
        list.CopyTextureRegion(&location(&under), 0, 0, 0, &location(back), Some(&under_box));
        list.ResourceBarrier(&[
            transition(back, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET),
            transition(&card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE),
            transition(&under, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE),
        ]);
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetGraphicsRootSignature(&pass.root);
        list.SetPipelineState(&pipeline);
        list.SetGraphicsRootDescriptorTable(0, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) });
        list.SetGraphicsRoot32BitConstants(1, CONSTANTS, params.as_ptr().cast(), 0);
        list.OMSetRenderTargets(1, Some(&target), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: x as f32,
            TopLeftY: y as f32,
            Width: w as f32,
            Height: h as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 }]);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
        list.DrawInstanced(3, 1, 0, 0);
        list.ResourceBarrier(&[
            transition(back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST),
            transition(&card, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST),
            transition(&under, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST),
        ]);
    }
    keep.extend([card, under, pixels.buffer.clone()]);
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_glass_shader_compiles() {
        use windows::core::s;
        crate::host::compile(super::SOURCE, s!("corner"), s!("vs_5_1")).expect("vertex shader");
        crate::host::compile(super::SOURCE, s!("glass"), s!("ps_5_1")).expect("pixel shader");
    }
}
