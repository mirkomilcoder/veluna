//! The user's own pictures: the "Veluna" folder inside Windows' Pictures.
//! The window only ever names a file; paths are built and checked here.
use super::*;
use std::{fs, io};
use windows::Win32::UI::Shell::{FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

const EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "png", "bmp", "webp"];
/// Tiles shown at most; a bigger folder still applies by name.
const LISTED: usize = 60;
const PREVIEW_SIZE: u32 = 360;

fn own_dir() -> Result<PathBuf, String> {
    // SAFETY: `Text` frees the returned string after it is copied.
    let pictures = unsafe {
        let text = Text(
            SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None)
                .map_err(|error| error.to_string())?,
        );
        text.0.to_string().map_err(|error| error.to_string())?
    };
    Ok(PathBuf::from(pictures).join("Veluna"))
}

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
}

/// "Photo 2" comes before "Photo 10": digit runs compare as numbers, by
/// their length without leading zeros and then their digits.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(usize, String),
    Text(String),
}

fn natural_key(name: &str) -> Vec<Part> {
    let lower = name.to_lowercase();
    let mut parts = Vec::new();
    let mut rest = lower.as_str();
    while let Some(first) = rest.chars().next() {
        let number = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != number)
            .unwrap_or(rest.len());
        let (run, tail) = rest.split_at(end);
        parts.push(if number {
            let digits = run.trim_start_matches('0');
            Part::Number(digits.len(), digits.to_owned())
        } else {
            Part::Text(run.to_owned())
        });
        rest = tail;
    }
    parts
}

/// Every picture directly in `root`; empty when the folder is absent.
fn names(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| supported(Path::new(&entry.file_name())) && entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_by_cached_key(|name| (natural_key(name), name.clone()));
    names
}

/// The picture called `name` in `root`. Matching against the real listing
/// refuses separators, "..", drives, streams and any other kind of file.
fn resolve(root: &Path, name: &str) -> Result<PathBuf, String> {
    names(root)
        .into_iter()
        .find(|known| known == name)
        .map(|known| root.join(known))
        .ok_or_else(|| "That picture is not in the Veluna folder".into())
}

/// Copies `source` into `root` without ever replacing a file there.
fn import(source: &Path, root: &Path) -> Result<String, String> {
    if !supported(source) {
        return Err("Unsupported picture type".into());
    }
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("The picture has no usable name")?;
    fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let inside = source
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .zip(root.canonicalize().ok())
        .is_some_and(|(parent, root)| parent == root);
    if inside {
        return Ok(name.to_owned());
    }
    let mut input = fs::File::open(source).map_err(|error| error.to_string())?;
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let extension = source.extension().unwrap_or_default().to_string_lossy();
    for copy in 1..1000 {
        let candidate = if copy == 1 {
            name.to_owned()
        } else {
            format!("{stem} ({copy}).{extension}")
        };
        let target = root.join(&candidate);
        let mut output = match fs::File::create_new(&target) {
            Ok(output) => output,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.to_string()),
        };
        if let Err(error) = io::copy(&mut input, &mut output) {
            drop(output);
            // The half-written copy is this call's own file.
            let _ = fs::remove_file(&target);
            return Err(error.to_string());
        }
        return Ok(candidate);
    }
    Err("Too many pictures with that name".into())
}

/// Drops the transparent margin a thumbnail is padded with, so the tile's
/// `object-fit: cover` sees only the picture.
fn trimmed(image: veluna_shell::icons::IconImage) -> veluna_shell::icons::IconImage {
    let (width, height) = (image.width as usize, image.height as usize);
    if width == 0 || image.bgra.len() != width * height * 4 {
        return image;
    }
    let opaque = |x: usize, y: usize| image.bgra[(y * width + x) * 4 + 3] != 0;
    let row = |y: &usize| (0..width).any(|x| opaque(x, *y));
    let column = |x: &usize| (0..height).any(|y| opaque(*x, y));
    let (Some(top), Some(bottom), Some(left), Some(right)) = (
        (0..height).find(row),
        (0..height).rev().find(row),
        (0..width).find(column),
        (0..width).rev().find(column),
    ) else {
        return image;
    };
    let bgra = (top..=bottom)
        .flat_map(|y| &image.bgra[(y * width + left) * 4..(y * width + right + 1) * 4])
        .copied()
        .collect();
    veluna_shell::icons::IconImage {
        width: (right - left + 1) as u32,
        height: (bottom - top + 1) as u32,
        bgra,
    }
}

#[tauri::command]
pub async fn own_wallpapers() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut listed = own_dir().map(|root| names(&root)).unwrap_or_default();
        listed.truncate(LISTED);
        listed
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn own_wallpaper_preview(name: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = resolve(&own_dir().ok()?, &name).ok()?;
        let _apartment = Apartment::new().ok()?;
        let image = veluna_shell::icons::thumbnail(&path.to_string_lossy(), PREVIEW_SIZE)?;
        crate::data_uri(trimmed(image))
    })
    .await
    .ok()
    .flatten()
}

/// Only accepts the name of a listed picture, never a path.
#[tauri::command]
pub async fn apply_own_wallpaper(name: String) -> Result<(), String> {
    let guard = ApplyGuard::acquire()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        set_static(&resolve(&own_dir()?, &name)?)?;
        veluna_shell::dock_link::notify_wallpaper_changed();
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Asks for a picture and keeps a copy in the folder, whose name it returns;
/// `None` if the user cancels. `images` names the dialog's file type.
#[tauri::command]
pub async fn add_own_wallpaper(
    window: tauri::WebviewWindow,
    images: String,
) -> Result<Option<String>, String> {
    let owner = window
        .hwnd()
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = veluna_shell::folder::pick_wallpaper(owner, &images) else {
            return Ok(None);
        };
        import(Path::new(&picked), &own_dir()?).map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The picture on the desktop now, when it is one of the folder's.
#[tauri::command]
pub async fn own_wallpaper_selection() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = own_dir().ok()?;
        let current = with_desktop(|desktop| {
            let text = Text(
                unsafe { desktop.GetWallpaper(PCWSTR::null()) }
                    .map_err(|error| error.to_string())?,
            );
            if text.0.is_null() {
                return Ok(String::new());
            }
            unsafe { text.0.to_string() }.map_err(|error| error.to_string())
        })
        .ok()?;
        names(&root)
            .into_iter()
            .find(|name| root.join(name).to_string_lossy().to_lowercase() == current.to_lowercase())
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_naturally_and_only_listed_files_resolve() {
        let root = env::temp_dir().join(format!("veluna-own-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert!(names(&root).is_empty());
        fs::create_dir_all(&root).unwrap();
        for name in ["b10.jpg", "b2.PNG", "a.webp", "notes.txt"] {
            fs::write(root.join(name), name).unwrap();
        }
        assert_eq!(names(&root), ["a.webp", "b2.PNG", "b10.jpg"]);
        assert!(resolve(&root, "a.webp").is_ok());
        for name in [
            "",
            "..",
            "notes.txt",
            "../a.webp",
            ".\\a.webp",
            "C:\\a.webp",
        ] {
            assert!(resolve(&root, name).is_err(), "{name}");
        }
        // Inside the folder already: no second copy.
        assert_eq!(import(&root.join("a.webp"), &root).unwrap(), "a.webp");
        let target = root.join("Veluna");
        assert_eq!(import(&root.join("a.webp"), &target).unwrap(), "a.webp");
        assert_eq!(import(&root.join("a.webp"), &target).unwrap(), "a (2).webp");
        assert!(import(&root.join("notes.txt"), &target).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn padding_is_trimmed_from_a_preview() {
        let mut bgra = vec![0; 4 * 4 * 4];
        bgra[4 * 4..3 * 4 * 4].fill(255);
        let image = trimmed(veluna_shell::icons::IconImage {
            width: 4,
            height: 4,
            bgra,
        });
        assert_eq!((image.width, image.height, image.bgra.len()), (4, 2, 32));
    }
}
