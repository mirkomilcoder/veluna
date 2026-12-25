//! The order and the words of the rows: what every file has comes first and
//! speaks Veluna's language, what other programs add keeps its own words.

use veluna_config::Language;
use veluna_shell::{
    desktop_view::ItemOrder,
    file_menu::{Item, Picture, Row},
    icons::IconImage,
};

use crate::{
    menu::{Entry, MenuItem},
    strings,
};

/// What a row asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// A row the helper read; 0 stands for what a double click does.
    Run(u32),
    /// Something Explorer's own desktop does best.
    Explorer(ItemOrder),
}

fn pick(uz: &'static str, ru: &'static str, en: &'static str) -> &'static str {
    match strings::language() {
        Language::Uz => uz,
        Language::Ru => ru,
        _ => en,
    }
}

/// The place, sign and words of the rows Windows itself adds.
fn known(verb: &str) -> Option<(Group, char, &'static str)> {
    use Group::{Edit, File, Open, Share};
    Some(match verb {
        "open" => (Open, '\u{E8E5}', pick("Ochish", "Открыть", "Open")),
        "runas" => (
            Open,
            '\u{E7EF}',
            pick(
                "Administrator sifatida ochish",
                "Запуск от имени администратора",
                "Run as administrator",
            ),
        ),
        "edit" => (Open, '\u{E70F}', pick("Tahrirlash", "Изменить", "Edit")),
        "print" => (Open, '\u{E749}', pick("Chop etish", "Печать", "Print")),
        "openas" => (
            Open,
            '\u{E7AC}',
            pick(
                "Boshqa dastur bilan ochish",
                "Открыть с помощью",
                "Open with",
            ),
        ),
        "opencontaining" | "openfilelocation" => (
            Open,
            '\u{E838}',
            pick("Joylashgan jildi", "Расположение файла", "Show in folder"),
        ),
        "empty" => (
            Open,
            '\u{E74D}',
            pick(
                "Savatni bo‘shatish",
                "Очистить корзину",
                "Empty Recycle Bin",
            ),
        ),
        "cut" => (Edit, '\u{E8C6}', pick("Kesish", "Вырезать", "Cut")),
        "copy" => (Edit, '\u{E8C8}', pick("Nusxalash", "Копировать", "Copy")),
        "copyaspath" => (
            Edit,
            '\u{E71B}',
            pick("Yo‘lini nusxalash", "Копировать как путь", "Copy as path"),
        ),
        "paste" => (Edit, '\u{E77F}', pick("Qo‘yish", "Вставить", "Paste")),
        "rename" => (
            File,
            '\u{E8AC}',
            pick("Nomini o‘zgartirish", "Переименовать", "Rename"),
        ),
        "link" => (
            File,
            '\u{E8A7}',
            pick("Yorliq yaratish", "Создать ярлык", "Create shortcut"),
        ),
        "delete" => (File, '\u{E74D}', pick("O‘chirish", "Удалить", "Delete")),
        "windows.modernshare" => (Share, '\u{E72D}', pick("Ulashish", "Поделиться", "Share")),
        "pintostartscreen" => (
            Share,
            '\u{E718}',
            pick(
                "Boshlash menyusiga mahkamlash",
                "Закрепить на начальном экране",
                "Pin to Start",
            ),
        ),
        _ => return None,
    })
}

fn explorer(verb: &str) -> Option<ItemOrder> {
    Some(match verb {
        "cut" => ItemOrder::Cut,
        "copy" => ItemOrder::Copy,
        "rename" => ItemOrder::Rename,
        "link" => ItemOrder::Link,
        "delete" => ItemOrder::Delete,
        "properties" => ItemOrder::Properties,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Open,
    Edit,
    File,
    Share,
}

/// The rows of a menu Windows would open here, or those every file has while
/// the helper is still reading.
pub fn rows(read: Option<&[Row]>) -> (Vec<MenuItem>, Vec<Choice>) {
    let mut build = Build {
        choices: Vec::new(),
        groups: Default::default(),
        more: Vec::new(),
    };
    let items = match read {
        Some(rows) if !rows.is_empty() => {
            for row in rows {
                if let Row::Item(item) = row {
                    build.add(item);
                }
            }
            let has = |verb| {
                rows.iter()
                    .any(|row| matches!(row, Row::Item(item) if item.verb == verb))
            };
            build.finish(has("properties"))
        }
        _ => {
            for verb in ["open", "cut", "copy", "rename", "link", "delete"] {
                build.add(&Item {
                    verb: verb.into(),
                    enabled: true,
                    ..Item::default()
                });
            }
            build.finish(true)
        }
    };
    (items, build.choices)
}

struct Build {
    choices: Vec<Choice>,
    groups: [Vec<(char, MenuItem)>; 4],
    /// What other programs add, behind one row.
    more: Vec<MenuItem>,
}

impl Build {
    fn command(&mut self, choice: Choice) -> u32 {
        self.choices.push(choice);
        self.choices.len() as u32
    }

    fn choice(item: &Item) -> Choice {
        explorer(&item.verb).map_or(Choice::Run(item.id), Choice::Explorer)
    }

    fn add(&mut self, item: &Item) {
        if item.verb == "properties" {
            return;
        }
        if !item.rows.is_empty() {
            self.add_menu(item);
            return;
        }
        match known(&item.verb) {
            Some((group, glyph, label)) => {
                let command = self.command(Self::choice(item));
                let row = Entry::action(command, glyph, label).enabled(item.enabled);
                self.groups[group as usize].push((glyph, row.into()));
            }
            // What a double click does, when it is not "open": "play", say.
            None if item.default => {
                let command = self.command(Choice::Run(item.id));
                let row = Entry::action(command, '\u{E8E5}', words(&item.text));
                self.groups[Group::Open as usize].insert(0, ('\u{E8E5}', row.into()));
            }
            None => {
                let row = self.plain(item);
                self.more.push(row);
            }
        }
    }

    /// A row in its own words, with its own picture.
    fn plain(&mut self, item: &Item) -> MenuItem {
        let command = self.command(Self::choice(item));
        Entry::choice(command, words(&item.text), item.checked)
            .enabled(item.enabled)
            .picture(item.picture.as_ref().map(picture))
            .into()
    }

    fn add_menu(&mut self, item: &Item) {
        let below = self.flat(&item.rows);
        let title = strings_only(&item.text);
        let opens_with = item
            .rows
            .iter()
            .any(|row| matches!(row, Row::Item(item) if item.verb == "openas"));
        if opens_with {
            let (group, glyph, label) = known("openas").unwrap_or((Group::Open, '\u{E7AC}', ""));
            let row = Entry::submenu(glyph, label, below);
            self.groups[group as usize].push((glyph, row.into()));
        } else if ["Отправить", "Send to", "Yuborish"].contains(&title.as_str()) {
            let label = pick("Yuborish", "Отправить", "Send to");
            let row = Entry::submenu('\u{E724}', label, below);
            self.groups[Group::Share as usize].push(('\u{E724}', row.into()));
        } else if let Some(own) = &item.picture {
            // A program with a menu and a face of its own, such as an archiver.
            let row = Entry::submenu('\u{E712}', words(&item.text), below)
                .picture(Some(picture(own)));
            self.groups[Group::Share as usize].push(('\0', row.into()));
        } else {
            self.more.push(MenuItem::Header(title));
            self.more.extend(below);
        }
    }

    /// Menus open one level deep: what lies deeper follows under its title.
    fn flat(&mut self, rows: &[Row]) -> Vec<MenuItem> {
        let mut items = Vec::new();
        for row in rows {
            match row {
                Row::Line => items.push(MenuItem::Separator),
                Row::Item(item) if item.rows.is_empty() => items.push(self.plain(item)),
                Row::Item(item) => {
                    items.push(MenuItem::Header(strings_only(&item.text)));
                    items.extend(self.flat(&item.rows));
                }
            }
        }
        items
    }

    fn finish(&mut self, properties: bool) -> Vec<MenuItem> {
        let mut items: Vec<MenuItem> = Vec::new();
        let more = std::mem::take(&mut self.more);
        let mut groups = std::mem::take(&mut self.groups);
        // The order people know, whatever order the programs came in.
        const ORDER: &str = "\u{E8E5}\u{E7EF}\u{E7AC}\u{E838}\u{E70F}\u{E749}\u{E8C6}\u{E8C8}\u{E77F}\u{E71B}\u{E8AC}\u{E8A7}\u{E74D}\u{E72D}\u{E724}\u{E718}\0";
        for group in &mut groups {
            group.sort_by_key(|(glyph, _)| ORDER.chars().position(|known| known == *glyph));
        }
        for group in groups {
            if group.is_empty() {
                continue;
            }
            if !items.is_empty() {
                items.push(MenuItem::Separator);
            }
            items.extend(group.into_iter().map(|(_, row)| row));
        }
        if !more.is_empty() {
            let label = pick("Boshqa amallar", "Другие действия", "More actions");
            items.push(Entry::submenu('\u{E712}', label, more).into());
        }
        items.push(MenuItem::Separator);
        if properties {
            let command = self.command(Choice::Explorer(ItemOrder::Properties));
            let label = pick("Xususiyatlari", "Свойства", "Properties");
            items.push(Entry::action(command, '\u{E946}', label).into());
        }
        let command = self.command(Choice::Explorer(ItemOrder::WindowsMenu));
        let label = pick("Windows menyusi", "Меню Windows", "Windows menu");
        items.push(Entry::action(command, '\u{E8C4}', label).into());
        items
    }
}

/// Programs underline any letter they like; here the letters would collide.
fn strings_only(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '&' {
            if letters.peek() == Some(&'&') {
                letters.next();
                plain.push('&');
            }
        } else {
            plain.push(letter);
        }
    }
    plain
}

/// The same for a row's label, in which `&` still underlines.
fn words(text: &str) -> String {
    strings_only(text).replace('&', "&&")
}

fn picture(own: &Picture) -> IconImage {
    IconImage {
        width: own.width,
        height: own.height,
        bgra: own.bgra.clone(),
    }
}

#[cfg(test)]
mod tests;
