use super::*;

fn row(id: u32, verb: &str, text: &str) -> Row {
    Row::Item(Item {
        id,
        verb: verb.into(),
        text: text.into(),
        enabled: true,
        default: verb == "open",
        ..Item::default()
    })
}

fn menu(text: &str, pictured: bool, rows: Vec<Row>) -> Row {
    Row::Item(Item {
        text: text.into(),
        enabled: true,
        picture: pictured.then(|| Picture {
            width: 1,
            height: 1,
            bgra: vec![1, 2, 3, 255],
        }),
        rows,
        ..Item::default()
    })
}

/// Commands, labels: `(depth, command, label)`.
fn walk(items: &[MenuItem], depth: usize, seen: &mut Vec<(usize, Option<u32>, String)>) {
    for item in items {
        if let Some((command, _, label, below)) = item.outline() {
            seen.push((depth, command, label.to_owned()));
            walk(below, depth + 1, seen);
        }
    }
}

fn read() -> Vec<Row> {
    vec![
        row(9, "open", "&Открыть"),
        row(10, "runas", "Запуск"),
        row(11, "tailscale", "Send with R&&D..."),
        menu(
            "WinRAR",
            true,
            vec![row(20, "", "Добавить"), row(21, "", "Извлечь")],
        ),
        menu(
            "Открыть с помощь&ю",
            false,
            vec![row(30, "", "Блокнот"), Row::Line, row(31, "openas", "Другое")],
        ),
        menu("&Доступ", false, vec![row(40, "", "Отдельные люди...")]),
        Row::Line,
        menu("Отправит&ь", false, vec![row(50, "", "Документы")]),
        row(60, "cut", "В&ырезать"),
        row(61, "copy", "&Копировать"),
        row(62, "link", "Создать &ярлык"),
        row(63, "delete", "&Удалить"),
        row(64, "rename", "Переи&меновать"),
        row(65, "properties", "Сво&йства"),
    ]
}

#[test]
fn no_row_of_the_menu_is_lost_and_each_does_its_own_thing() {
    let (items, choices) = rows(Some(&read()));
    let mut seen = Vec::new();
    walk(&items, 0, &mut seen);
    assert!(seen.iter().all(|(depth, ..)| *depth <= 1), "{seen:?}");
    let mut commands: Vec<_> = seen.iter().filter_map(|(_, command, _)| *command).collect();
    commands.sort_unstable();
    assert_eq!(commands, (1..=choices.len() as u32).collect::<Vec<_>>());
    for id in [9, 10, 11, 20, 21, 30, 31, 40, 50] {
        let there = choices
            .iter()
            .filter(|&&choice| choice == Choice::Run(id))
            .count();
        assert_eq!(there, 1, "{id}");
    }
    for order in [
        ItemOrder::Cut,
        ItemOrder::Copy,
        ItemOrder::Link,
        ItemOrder::Delete,
        ItemOrder::Rename,
        ItemOrder::Properties,
        ItemOrder::WindowsMenu,
    ] {
        assert!(choices.contains(&Choice::Explorer(order)), "{order:?}");
    }
    // Opening first, Windows' menu last, and "&" as a letter stays one.
    assert_eq!(choices[seen[0].1.unwrap() as usize - 1], Choice::Run(9));
    assert_eq!(
        choices[seen.last().unwrap().1.unwrap() as usize - 1],
        Choice::Explorer(ItemOrder::WindowsMenu)
    );
    assert!(seen.iter().any(|(_, _, label)| label == "Send with R&&D..."));
}

#[test]
fn the_menu_opens_without_the_helper_too() {
    let (items, choices) = rows(None);
    assert!(items.len() >= 8);
    assert_eq!(choices[0], Choice::Run(0));
    assert!(choices.contains(&Choice::Explorer(ItemOrder::Properties)));
    assert!(choices.contains(&Choice::Explorer(ItemOrder::WindowsMenu)));
}

#[test]
fn what_an_icon_cannot_do_is_not_offered() {
    // The Recycle Bin: nothing to cut, rename or delete.
    let (_, choices) = rows(Some(&[row(3, "open", "Открыть"), row(4, "empty", "Очистить")]));
    assert_eq!(
        choices,
        [
            Choice::Run(3),
            Choice::Run(4),
            Choice::Explorer(ItemOrder::WindowsMenu)
        ]
    );
}
