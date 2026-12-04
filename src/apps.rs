use crate::config::Pin;
use std::path::Path;
use windows::{
    core::{Result, HSTRING, PWSTR},
    Win32::{
        System::Com::{CoTaskMemFree, IBindCtx},
        UI::Shell::*,
    },
};

pub fn desktop() -> Vec<Pin> {
    let mut out = Vec::new();
    if let Some(dir) = dirs::desktop_dir() {
        collect(&dir, &mut out);
    }
    if let Ok(public) = std::env::var("PUBLIC") {
        collect(&Path::new(&public).join("Desktop"), &mut out);
    }
    sorted(out)
}

pub fn installed() -> Vec<Pin> {
    sorted(unsafe { apps_folder() }.unwrap_or_default())
}

pub fn from_path(path: &Path) -> Pin {
    let shortcut = path.extension().is_some_and(|e| {
        ["lnk", "url", "exe"].iter().any(|x| e.eq_ignore_ascii_case(x))
    });
    let name = if shortcut { path.file_stem() } else { path.file_name() };
    let target = path.to_string_lossy().into_owned();
    let name = name.map_or_else(|| target.clone(), |n| n.to_string_lossy().into_owned());
    Pin { name, target }
}

fn sorted(mut list: Vec<Pin>) -> Vec<Pin> {
    list.sort_by_cached_key(|a| a.name.to_lowercase());
    list.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    list
}

fn is_noise(name: &str, target: &str) -> bool {
    const WORDS: [&str; 15] = [
        "help", "readme", "manual", "manuals", "manuel", "documentation", "docs", "licence",
        "license", "faq", "faqs", "website", "uninstall", "tutorial", "reference",
    ];
    const PHRASES: [&str; 9] = [
        "désinstall", "release notes", "user guide", "web site", "page d'accueil", "on the web",
        "module docs", "read me", "aide de ",
    ];
    const PAGES: [&str; 8] = [".url", ".htm", ".html", ".chm", ".pdf", ".txt", ".rtf", ".md"];
    let n = name.to_lowercase();
    let t = target.to_lowercase();
    n.split(|c: char| !c.is_alphanumeric()).any(|w| WORDS.contains(&w))
        || PHRASES.iter().any(|p| n.contains(p))
        || t.contains("\\http")
        || (t.starts_with("shell:") && PAGES.iter().any(|e| t.ends_with(e)))
}

fn collect(dir: &Path, out: &mut Vec<Pin>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        if file.starts_with('.') || file.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        out.push(from_path(&path));
    }
}

unsafe fn take_string(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

unsafe fn apps_folder() -> Result<Vec<Pin>> {
    let folder: IShellItem =
        SHCreateItemFromParsingName(&HSTRING::from("shell:AppsFolder"), None::<&IBindCtx>)?;
    let items: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
    let mut out = Vec::new();
    loop {
        let mut slot = [None];
        let mut fetched = 0;
        if items.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
            break;
        }
        let Some(item) = slot[0].take() else { break };
        let name = take_string(item.GetDisplayName(SIGDN_NORMALDISPLAY)?);
        let id = take_string(item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)?);
        let target = format!("shell:AppsFolder\\{id}");
        if !is_noise(&name, &target) {
            out.push(Pin { name, target });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_installed_apps_with_icons() {
        unsafe {
            use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let apps = installed();
        assert!(apps.len() > 5, "{} applications", apps.len());
        let with_icon = apps.iter().take(10).filter(|a| crate::icons::extract(&a.target, 44).is_some()).count();
        assert!(with_icon > 5, "{with_icon} icônes");
        println!("{} applications après filtrage", apps.len());
    }

    #[test]
    fn hides_help_and_web_shortcuts() {
        assert!(is_noise("7-Zip Help", "shell:AppsFolder\\x"));
        assert!(is_noise("Python 3.13 Module Docs (64-bit)", "shell:AppsFolder\\x"));
        assert!(is_noise("Site", "shell:AppsFolder\\C:\\x\\page.url"));
        assert!(is_noise("Rustup", "shell:AppsFolder\\https://rustup.rs"));
        assert!(!is_noise("Obtenir de l'aide", "shell:AppsFolder\\Microsoft.GetHelp"));
        assert!(!is_noise("FL Studio 2025", "shell:AppsFolder\\Image-Line.FL"));
    }

    #[test]
    fn names_pins_from_paths() {
        assert_eq!(from_path(Path::new(r"C:\x\FL Studio.lnk")).name, "FL Studio");
        assert_eq!(from_path(Path::new(r"C:\x\Mes.Sons")).name, "Mes.Sons");
    }
}
