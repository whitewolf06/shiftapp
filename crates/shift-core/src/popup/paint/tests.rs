use super::*;

#[test]
fn cached_frame_matches_fresh_paint_and_never_freezes_the_meters_or_theme() {
    let _fonts = crate::popup::theme::Fonts::load();
    let mut target = dib::Dib::new(HDC::default(), WIDTH, HEIGHT).unwrap();
    let mut paint = |view: &View| {
        assert!(draw(target.dc(), view));
        target.pixels().unwrap().to_vec()
    };
    let mut view = View {
        dpi: 96,
        ram: Some(42),
        ..Default::default()
    };
    let first = paint(&view);
    let cached_dc = FIRST.with_borrow(|entry| entry.as_ref().unwrap().1.dc());
    assert_eq!(first, paint(&view));
    assert_eq!(
        cached_dc,
        FIRST.with_borrow(|entry| entry.as_ref().unwrap().1.dc())
    );

    view.cpu = Some(55);
    assert_ne!(first, paint(&view));
    view.cpu = None;
    assert_eq!(first, paint(&view));
    for change in 0..4 {
        let before = paint(&view);
        match change {
            0 => view.ram = Some(71),
            1 => view.active = true,
            2 => view.light = true,
            _ => view.status = "Тест".into(),
        }
        let changed = paint(&view);
        assert_ne!(before, changed);
        clear();
        assert_eq!(changed, paint(&view));
    }
    clear();
    assert!(FIRST.with_borrow(Option::is_none));
}
