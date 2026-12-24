use super::*;

#[test]
fn timer_controls_extend_and_cancel_the_request_without_mcp() {
    let dashboard = Dashboard::default();
    let mut view = View {
        dpi: 96,
        ..Default::default()
    };
    view.use_timer(Item::Awake, &dashboard);
    assert!(view.timer.open);
    assert_eq!(view.hit(130, 406), None);
    let select = view.hit(160, 178).unwrap();
    assert_eq!(select, Item::Timer(Hours(3, false)));
    view.use_timer(select, &dashboard);
    assert!(dashboard.awake().remaining_seconds.unwrap().abs_diff(10800) < 2);
    let plus = view.hit(54, 177).unwrap();
    assert_eq!(plus, Item::Timer(Hours(1, true)));
    view.use_timer(plus, &dashboard);
    assert!(dashboard.awake().remaining_seconds.unwrap().abs_diff(14400) < 2);
    for c in b"2790" {
        assert!(view.timer_key((*c).into()));
    }
    view.use_timer(Item::Timer(Apply), &dashboard);
    assert!(view.timer.error.is_some());
    assert!(dashboard.awake().active);
    for c in b"2345" {
        assert!(view.timer_key((*c).into()));
    }
    assert_eq!(view.timer.time(), "23:45");
    view.use_timer(Item::Timer(Later), &dashboard);
    assert_eq!(view.timer.time(), "00:00");
    view.use_timer(Item::Timer(Earlier), &dashboard);
    assert_eq!(view.timer.time(), "23:45");
    view.use_timer(Item::Timer(Apply), &dashboard);
    assert_eq!(dashboard.awake().until_local.as_deref(), Some("23:45"));
    view.use_timer(Item::Timer(Forever), &dashboard);
    assert_eq!(dashboard.awake().countdown(), "До отмены");
    let cancel = view.hit(130, 406).unwrap();
    view.use_timer(cancel, &dashboard);
    assert!(!dashboard.awake().active);
    assert!(view.timer_key(VK_ESCAPE.0));
    assert!(!view.timer.open);
    assert_eq!(view.focus, Some(Item::Awake));
}

#[test]
fn control_centers_share_hit_testing_at_all_scales() {
    for dpi in [96u32, 120, 144, 192] {
        let view = View {
            dpi,
            timer: Editor {
                open: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let px = |v: i32| v * dpi as i32 / 96;
        for (item, [x, y, w, h]) in view.timer.controls() {
            assert_eq!(
                view.hit(px(x + w / 2), px(y + h / 2)),
                view.enabled(item).then_some(item)
            );
        }
    }
}
