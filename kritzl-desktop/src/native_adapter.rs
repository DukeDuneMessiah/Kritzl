//! Graphics adapter on Windows: the GPU driving the panel, preferably with the DXGI flip model.
use eframe::wgpu;

fn rank(info: &wgpu::AdapterInfo, preference: wgpu::PowerPreference) -> u32 {
    let wanted = match preference {
        wgpu::PowerPreference::HighPerformance => wgpu::DeviceType::DiscreteGpu,
        _ => wgpu::DeviceType::IntegratedGpu,
    };
    // The GPU driving the panel weighs more than the API: otherwise a copy between the GPUs would be added.
    let mut score = 0;
    if info.device_type == wanted {
        score += 8;
    } else if matches!(
        info.device_type,
        wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
    ) {
        score += 4;
    }
    // OpenGL only as the last resort: old Intel drivers place its picture too low (see `title_bar::needs_system_frame`).
    score
        + match info.backend {
            wgpu::Backend::Dx12 => 2,
            wgpu::Backend::Vulkan => 1,
            _ => 0,
        }
}

pub fn select(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
    preference: wgpu::PowerPreference,
) -> Result<wgpu::Adapter, String> {
    adapters
        .iter()
        .filter(|adapter| surface.is_none_or(|surface| adapter.is_surface_supported(surface)))
        .max_by_key(|adapter| rank(&adapter.get_info(), preference))
        .cloned()
        .ok_or_else(|| "Kein Grafikadapter für dieses Fenster.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opengl_is_only_taken_when_the_same_gpu_offers_nothing_else() {
        let info = |device, backend| wgpu::AdapterInfo::new(device, backend);
        let rank = |device, backend| rank(&info(device, backend), wgpu::PowerPreference::LowPower);
        use wgpu::{Backend as B, DeviceType as D};
        assert!(rank(D::IntegratedGpu, B::Dx12) > rank(D::IntegratedGpu, B::Vulkan));
        assert!(rank(D::IntegratedGpu, B::Vulkan) > rank(D::IntegratedGpu, B::Gl));
        // The GPU that drives the panel still weighs more than the interface.
        assert!(rank(D::IntegratedGpu, B::Gl) > rank(D::DiscreteGpu, B::Dx12));
    }
}
