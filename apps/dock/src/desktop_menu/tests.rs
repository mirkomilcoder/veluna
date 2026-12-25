use super::*;

#[test]
fn every_row_has_an_order_of_its_own() {
    let state = State {
        sort: Some(Sort::Kind),
        size: 48,
        arranged: false,
        on_grid: true,
    };
    let (items, choices) = rows(state, false, POINT { x: 7, y: 9 });
    let mut commands = Vec::new();
    let mut marked = Vec::new();
    fn walk(items: &[MenuItem], commands: &mut Vec<u32>, marked: &mut Vec<u32>) {
        for item in items {
            if let Some((command, checked, _, below)) = item.outline() {
                commands.extend(command);
                marked.extend(command.filter(|_| checked));
                walk(below, commands, marked);
            }
        }
    }
    walk(&items, &mut commands, &mut marked);
    commands.sort_unstable();
    assert_eq!(commands, (1..=choices.len() as u32).collect::<Vec<_>>());
    let marked: Vec<_> = marked
        .iter()
        .map(|&command| &choices[command as usize - 1])
        .collect();
    assert_eq!(
        marked,
        [
            &Choice::Desktop(Task::Sort(Sort::Kind)),
            &Choice::Desktop(Task::IconSize(48)),
            &Choice::Desktop(Task::Grid(false)),
        ]
    );
    assert!(choices.contains(&Choice::Desktop(Task::WindowsMenu((7, 9)))));
}
