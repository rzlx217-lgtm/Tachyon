/// Whether the swapchain can take a window of `width` x `height`: each side from 1 to the
/// device's `max_texture_dimension_2d` (`max`), else `Surface::configure` panics. 0 is a
/// minimized window. Past `max`: Windows lets a program size a window up to 65535 pixels
/// (`SetWindowPos`), a 984x65496 client area, when an RTX 5080 takes 32768. Vanilla's
/// `Window.onFramebufferResize` likewise keeps the last size for one that is not positive.
pub(crate) fn drawable_size(width: u32, height: u32, max: u32) -> bool {
    (1..=max).contains(&width) && (1..=max).contains(&height)
}

/// While a native window is detached, even a valid resize must leave the
/// renderer suspended. Creating an offscreen target would hide the window loss.
pub(crate) fn can_resize(detached: bool, width: u32, height: u32, max: u32) -> bool {
    !detached && drawable_size(width, height, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tachyon_resize_waits_for_a_new_surface() {
        assert!(!can_resize(true, 2400, 1080, 8192));
        assert!(!can_resize(false, 0, 1080, 8192));
        assert!(!can_resize(false, 2400, 8193, 8192));
        assert!(can_resize(false, 2400, 1080, 8192));
    }
}
