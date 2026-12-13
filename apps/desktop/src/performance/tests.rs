use super::*;

#[test]
fn idle_time_affects_fps_but_not_frame_work_or_spike_attribution() {
    let now = Instant::now();
    let mut h = History::default();
    for i in 0..FRAMES {
        h.frames.push_back(Frame {
            at: now - Duration::from_secs(u64::from(i < FRAMES - 1) * 5),
            update: if i == 17 { 20. } else { 2. },
            encode: if i == 18 { 4. } else { 1. },
        });
    }
    let snap = Snapshot::new(&h, now);
    assert_eq!(snap.fps, 1);
    assert_eq!(snap.percentiles, [Some(3.); 3]);
    assert_eq!(snap.spike, [Some(20.), Some(1.)]);
    assert!(snap.bars.contains(&21.));
    assert!(snap.bars.len() <= 64);
}
