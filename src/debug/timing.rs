//! Measures how much time each part of a frame takes on the processor.
//!
//! The game runs a small schedule before and after each schedule that it
//! measures. The rendering has its own thread on the desktop, so its times are
//! not part of the time of the main thread.

use std::{
    fmt::Write,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use bevy::{
    app::{FixedMainScheduleOrder, MainScheduleOrder},
    diagnostic::{
        Diagnostic, DiagnosticPath, Diagnostics, DiagnosticsStore, FrameTimeDiagnosticsPlugin,
        RegisterDiagnostic,
    },
    ecs::schedule::ScheduleLabel,
    platform::time::Instant,
    prelude::*,
    render::{
        Render, RenderApp, RenderScheduleOrder, diagnostic::RenderDiagnosticsPlugin,
        view::window::prepare_windows,
    },
};

/// The panel forgets a render pass that did not run for this time.
const MAX_AGE: Duration = Duration::from_secs(1);

/// A part of the frame on the main thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Forces,
    Physics,
    Update,
    PostUpdate,
    /// All the parts above, and the rest of the main thread.
    Main,
}

impl Part {
    const ALL: [Self; 5] = [
        Self::Forces,
        Self::Physics,
        Self::Update,
        Self::PostUpdate,
        Self::Main,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Forces => "  Forces, sail, islands",
            Self::Physics => "  Physics engine",
            Self::Update => "  Update",
            Self::PostUpdate => "  PostUpdate",
            Self::Main => "Main thread",
        }
    }

    fn path(self) -> DiagnosticPath {
        DiagnosticPath::new(format!("main/{self:?}"))
    }
}

/// Runs just before a part.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct Start(Part);

/// Runs just after a part.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct End(Part);

/// Time of each part in this frame. A frame can contain several simulation
/// steps, or none.
#[derive(Resource, Default)]
struct Stopwatch {
    starts: [Option<Instant>; Part::ALL.len()],
    totals: [Duration; Part::ALL.len()],
}

impl Stopwatch {
    fn start(&mut self, part: Part) {
        self.starts[part as usize] = Some(Instant::now());
    }

    fn end(&mut self, part: Part) {
        if let Some(start) = self.starts[part as usize].take() {
            self.totals[part as usize] += start.elapsed();
        }
    }
}

const RENDER_WORK: DiagnosticPath = DiagnosticPath::const_new("render_thread/work");
const RENDER_WAIT: DiagnosticPath = DiagnosticPath::const_new("render_thread/wait");

/// Times of the last frame of the render thread, in microseconds. Both threads
/// share them.
#[derive(Resource, Clone, Default)]
struct RenderTimes(Arc<RenderCounters>);

#[derive(Default)]
struct RenderCounters {
    work: AtomicU64,
    wait: AtomicU64,
}

/// Runs before and after the `Render` schedule.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct RenderStart;

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct RenderEnd;

#[derive(Resource)]
struct RenderStopwatch {
    start: Instant,
    wait_start: Instant,
    wait: Duration,
}

pub struct TimingPlugin {
    /// True to measure each render pass too, which itself takes some time.
    pub has_render_passes: bool,
}

impl Plugin for TimingPlugin {
    fn build(&self, app: &mut App) {
        if self.has_render_passes {
            app.add_plugins(RenderDiagnosticsPlugin);
        }
        let times = RenderTimes::default();
        app.init_resource::<Stopwatch>()
            .insert_resource(times.clone());
        for part in Part::ALL {
            app.register_diagnostic(Diagnostic::new(part.path()))
                .add_systems(Start(part), move |mut watch: ResMut<Stopwatch>| {
                    watch.start(part);
                })
                .add_systems(End(part), move |mut watch: ResMut<Stopwatch>| {
                    watch.end(part);
                });
        }
        app.register_diagnostic(Diagnostic::new(RENDER_WORK))
            .register_diagnostic(Diagnostic::new(RENDER_WAIT))
            .add_systems(First, publish);

        let mut order = app.world_mut().resource_mut::<MainScheduleOrder>();
        order.insert_before(First, Start(Part::Main));
        order.insert_after(Last, End(Part::Main));
        order.insert_before(Update, Start(Part::Update));
        order.insert_after(Update, End(Part::Update));
        order.insert_before(PostUpdate, Start(Part::PostUpdate));
        order.insert_after(PostUpdate, End(Part::PostUpdate));
        let mut order = app.world_mut().resource_mut::<FixedMainScheduleOrder>();
        order.insert_before(FixedUpdate, Start(Part::Forces));
        order.insert_after(FixedUpdate, End(Part::Forces));
        order.insert_before(FixedPostUpdate, Start(Part::Physics));
        order.insert_after(FixedPostUpdate, End(Part::Physics));

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let now = Instant::now();
        render_app
            .insert_resource(times)
            .insert_resource(RenderStopwatch {
                start: now,
                wait_start: now,
                wait: Duration::ZERO,
            })
            .add_systems(RenderStart, |mut watch: ResMut<RenderStopwatch>| {
                watch.start = Instant::now();
                watch.wait = Duration::ZERO;
            })
            // The game waits here for the screen, or for a slow graphics card.
            .add_systems(
                Render,
                (
                    (|mut watch: ResMut<RenderStopwatch>| watch.wait_start = Instant::now())
                        .before(prepare_windows),
                    (|mut watch: ResMut<RenderStopwatch>| watch.wait = watch.wait_start.elapsed())
                        .after(prepare_windows),
                ),
            )
            .add_systems(RenderEnd, share_render_times);
        let mut order = render_app.world_mut().resource_mut::<RenderScheduleOrder>();
        order.insert_before(Render, RenderStart);
        order.insert_after(Render, RenderEnd);
    }
}

fn share_render_times(watch: Res<RenderStopwatch>, times: Res<RenderTimes>) {
    let work = watch.start.elapsed().saturating_sub(watch.wait);
    let store = |counter: &AtomicU64, time: Duration| {
        counter.store(time.as_micros() as u64, Ordering::Relaxed);
    };
    store(&times.0.work, work);
    store(&times.0.wait, watch.wait);
}

/// Records the times of the last frame.
fn publish(
    mut watch: ResMut<Stopwatch>,
    render: Res<RenderTimes>,
    mut diagnostics: Diagnostics,
    mut has_frame: Local<bool>,
) {
    let totals = std::mem::take(&mut watch.totals);
    // There is no last frame at the start.
    if !std::mem::replace(&mut *has_frame, true) {
        return;
    }
    for part in Part::ALL {
        let time = totals[part as usize];
        diagnostics.add_measurement(&part.path(), || time.as_secs_f64() * 1000.0);
    }
    for (path, counter) in [(RENDER_WORK, &render.0.work), (RENDER_WAIT, &render.0.wait)] {
        diagnostics.add_measurement(&path, || counter.load(Ordering::Relaxed) as f64 / 1000.0);
    }
}

/// A table with the mean times of the last frames, in milliseconds.
pub fn report(store: &DiagnosticsStore) -> String {
    let mean = |path: &DiagnosticPath| store.get(path).and_then(Diagnostic::average);
    let mut text = format!("{:<28}{:>7}\n", "Milliseconds per frame", "CPU");
    let mut line = |name: &str, path: &DiagnosticPath| {
        let _ = writeln!(text, "{name:<28}{:>7.2}", mean(path).unwrap_or_default());
    };
    line("Frame", &FrameTimeDiagnosticsPlugin::FRAME_TIME);
    line(Part::Main.label(), &Part::Main.path());
    for part in Part::ALL.into_iter().filter(|part| *part != Part::Main) {
        line(part.label(), &part.path());
    }
    line("Rendering", &RENDER_WORK);
    line("  Wait for screen or GPU", &RENDER_WAIT);

    let passes = render_passes(store);
    if !passes.is_empty() {
        let _ = write!(text, "\n{:<28}{:>7}{:>7}", "Render pass", "CPU", "GPU");
    }
    for (name, cpu, gpu) in passes {
        let number = |time: Option<f64>| time.map_or("-".into(), |time| format!("{time:.2}"));
        let _ = write!(text, "\n{name:<28}{:>7}{:>7}", number(cpu), number(gpu));
    }
    text.trim_end().into()
}

/// Name, processor time and graphics card time of each pass, in milliseconds.
fn render_passes(store: &DiagnosticsStore) -> Vec<(&str, Option<f64>, Option<f64>)> {
    let mut passes: Vec<(&str, Option<f64>, Option<f64>)> = Vec::new();
    for diagnostic in store.iter() {
        let is_recent = diagnostic
            .measurement()
            .is_some_and(|last| last.time.elapsed() < MAX_AGE);
        let Some((name, field)) = diagnostic
            .path()
            .as_str()
            .strip_prefix("render/")
            .and_then(|path| path.rsplit_once('/'))
        else {
            continue;
        };
        if !is_recent || !["elapsed_cpu", "elapsed_gpu"].contains(&field) {
            continue;
        }
        let index = passes
            .iter()
            .position(|pass| pass.0 == name)
            .unwrap_or_else(|| {
                passes.push((name, None, None));
                passes.len() - 1
            });
        if field == "elapsed_cpu" {
            passes[index].1 = diagnostic.average();
        } else {
            passes[index].2 = diagnostic.average();
        }
    }
    passes.sort_by_key(|pass| pass.0);
    passes
}

#[cfg(test)]
mod tests {
    use bevy::diagnostic::DiagnosticMeasurement;

    use super::*;

    #[test]
    fn the_time_of_a_part_adds_up_over_the_steps_of_a_frame() {
        let mut watch = Stopwatch::default();
        for _ in 0..2 {
            watch.start(Part::Forces);
            std::thread::sleep(Duration::from_millis(2));
            watch.end(Part::Forces);
        }
        assert!(watch.totals[Part::Forces as usize] >= Duration::from_millis(4));
        assert_eq!(watch.totals[Part::Physics as usize], Duration::ZERO);
    }

    #[test]
    fn a_render_pass_has_one_line_with_both_times() {
        let mut store = DiagnosticsStore::default();
        for (path, value) in [
            ("render/shadows/elapsed_gpu", 2.0),
            ("render/shadows/elapsed_cpu", 1.0),
            ("render/shadows/vertex_shader_invocations", 9.0),
            ("fps", 60.0),
        ] {
            let mut diagnostic = Diagnostic::new(DiagnosticPath::new(path));
            diagnostic.add_measurement(DiagnosticMeasurement {
                time: Instant::now(),
                value,
            });
            store.add(diagnostic);
        }
        assert_eq!(render_passes(&store), [("shadows", Some(1.0), Some(2.0))]);
    }
}
