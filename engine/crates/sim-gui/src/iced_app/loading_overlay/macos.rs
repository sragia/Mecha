use std::f64::consts::TAU;
use std::time::Duration;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplication, NSWindow};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSNumber, NSString};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CALayer, CAMediaTiming, CAReplicatorLayer,
    CATransaction, CATransform3D, kCAFillModeBackwards,
};

const DIM: CGFloat = 0.5;
const FADE: f64 = 0.15;
const SPOKES: usize = 12;
const SPOKE: CGSize = CGSize { width: 4.0, height: 12.0 };
const SPINNER: CGFloat = 48.0;

/// A layer over everything the window draws. Layers get no mouse events.
pub(super) struct Overlay(Retained<CALayer>);

impl Overlay {
    pub(super) fn show(delay: Duration) -> Option<Self> {
        let window = game_window(MainThreadMarker::new()?)?;
        let root = window.contentView()?.layer()?;
        let bounds = root.bounds();
        let scale = window.backingScaleFactor();

        let layer = CALayer::layer();
        layer.setFrame(bounds);
        layer.setZPosition(1000.0);
        layer.setBackgroundColor(Some(&CGColor::new_generic_gray(0.0, DIM)));
        let center = CGPoint { x: bounds.size.width / 2.0, y: bounds.size.height / 2.0 };
        layer.addSublayer(&spinner(center, scale));
        appear_after(&layer, delay);
        root.addSublayer(&layer);
        commit();
        Some(Self(layer))
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.0.removeFromSuperlayer();
        commit();
    }
}

/// Hand the layers to the render server now: the run loop, which would do it, is about to
/// be blocked.
fn commit() {
    CATransaction::flush();
}

/// The window of winit. AppKit keeps helper windows next to it.
fn game_window(main_thread: MainThreadMarker) -> Option<Retained<NSWindow>> {
    NSApplication::sharedApplication(main_thread)
        .windows()
        .iter()
        .find(|window| {
            window.isVisible()
                && window
                    .contentView()
                    .is_some_and(|view| view.class().name().to_bytes().starts_with(b"Winit"))
        })
}

fn spinner(center: CGPoint, scale: CGFloat) -> Retained<CAReplicatorLayer> {
    let spinner = CAReplicatorLayer::new();
    spinner.setBounds(CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize { width: SPINNER, height: SPINNER },
    });
    spinner.setPosition(center);
    spinner.setInstanceCount(SPOKES as isize);
    spinner.setInstanceTransform(CATransform3D::new_rotation(-TAU / SPOKES as f64, 0.0, 0.0, 1.0));
    spinner.setInstanceDelay(1.0 / SPOKES as f64);

    let spoke = CALayer::layer();
    spoke.setFrame(CGRect {
        origin: CGPoint { x: (SPINNER - SPOKE.width) / 2.0, y: SPINNER - SPOKE.height },
        size: SPOKE,
    });
    spoke.setCornerRadius(SPOKE.width / 2.0);
    spoke.setContentsScale(scale);
    spoke.setBackgroundColor(Some(&CGColor::new_generic_gray(1.0, 1.0)));
    spoke.setOpacity(0.2);
    let fade = opacity(1.0, 0.2);
    fade.setDuration(1.0);
    fade.setRepeatCount(f32::INFINITY);
    spoke.addAnimation_forKey(&fade, None);
    spinner.addSublayer(&spoke);
    spinner
}

fn appear_after(layer: &CALayer, delay: Duration) {
    let appear = opacity(0.0, 1.0);
    appear.setBeginTime(CACurrentMediaTime() + delay.as_secs_f64());
    appear.setDuration(FADE);
    // SAFETY: a constant string of the framework.
    appear.setFillMode(unsafe { kCAFillModeBackwards });
    layer.addAnimation_forKey(&appear, None);
}

fn opacity(from: f64, to: f64) -> Retained<CABasicAnimation> {
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str("opacity")));
    let value = |number: f64| -> Retained<AnyObject> { NSNumber::new_f64(number).into() };
    // SAFETY: `opacity` takes numbers.
    unsafe {
        animation.setFromValue(Some(&value(from)));
        animation.setToValue(Some(&value(to)));
    }
    animation
}
