use super::*;

#[test]
fn a_family_comes_with_its_parent_or_its_dependents() {
    let ids = |q: &str| -> Vec<String> {
        let rows = vec![
            Row::new("a", "Защита от нехватки места"),
            Row::new("b", "Минимум свободного места").sub(true),
            Row::new("b2", "Проверять каждые").hint("Защита смотрит на диск").sub(true),
            Row::new("c", "Папка загрузок"),
        ];
        let ask = Ask::new(q);
        families(&"Группа".into(), &None, rows)
            .into_iter()
            .filter_map(|f| f.hit(&ask, "Раздел"))
            .flat_map(|h| h.rows(0))
            .map(|r| r.id.to_string())
            .collect()
    };
    assert_eq!(ids("минимум"), ["a", "b"], "a dependent brings the row it hangs on");
    assert_eq!(ids("защита"), ["a", "b", "b2"], "asked for by name, it brings them all");
    assert_eq!(ids("папк"), ["c"]);
    assert!(ids("порт").is_empty());
}

#[test]
fn quiet_texts_end_alike() {
    let end = |t: &str| said(t).replace('\u{a0}', " ");
    assert_eq!(end("Остальные ждут в очереди."), "Остальные ждут в очереди");
    assert_eq!(end("Off: files stay."), "Off: files stay");
    assert_eq!(end("Да. Подключений с запуска: 37"), "Да. Подключений с запуска: 37.");
    assert_eq!(end("Пусто: 10 с. Действует после перезапуска."), "Пусто: 10 с. Действует после перезапуска.");
    // A stop inside a name, a number or an ending of a file ends no sentence.
    assert_eq!(end("Файлы .torrent и config.toml, версия 2.5.0"), "Файлы .torrent и config.toml, версия 2.5.0");
    assert_eq!(end("Например, .part или .!bt"), "Например, .part или .!bt");
    assert_eq!(end("Спрашиваем роутер…"), "Спрашиваем роутер…");
    assert_eq!(end("Работает. Адрес: http://127.0.0.1:8080/"), "Работает. Адрес: http://127.0.0.1:8080/");
    assert_eq!(end("Здесь. D:\\Downloads"), "Здесь. D:\\Downloads");
    assert_eq!(end("其余的在队列中等待。"), "其余的在队列中等待");
    assert_eq!(end("已关闭。重启后生效"), "已关闭。重启后生效。");
    assert_eq!(end(""), "");
}

#[test]
fn the_icons_of_the_blocks_exist() {
    for name in [
        "inbox",
        "radio-tower",
        "check",
        "chevron-right",
        "folder",
        "folder-open",
        "file",
        "undo-2",
        "x",
        "search",
        "plus",
        "trash",
        "folder-plus",
        "circle-check",
    ] {
        let path = format!("icons/{name}.svg");
        let bytes = gpui_kit::AssetSource::load(&gpui_kit::assets::AllAssets, &path)
            .expect("AllAssets load error");
        assert!(bytes.is_some_and(|b| !b.is_empty()), "missing {path}");
    }
}
