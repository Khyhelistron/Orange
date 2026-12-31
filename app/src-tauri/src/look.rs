//! Live guidance during the first start: looks at the phone's screen and says what to do next, in the words that stand there.
use crate::{emulator::Emulator, msg, store::Msg};
use base64::Engine;
use regex::Regex;
use serde_json::{json, Value};
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
};

/// Something on the screen: its text and where it is (left, top, right, bottom, in pixels of the phone).
#[derive(Clone, Debug, PartialEq)]
pub struct Bit {
    pub text: String,
    pub at: [i64; 4],
    field: bool,
    secret: bool,
}
#[derive(Debug)]
pub struct Hint {
    pub say: Msg,
    pub mark: Option<[i64; 4]>,
    pub done: bool, // the game's lobby is open
}
#[cfg(test)]
pub fn bit(text: &str, at: [i64; 4]) -> Bit {
    Bit { text: text.into(), at, field: false, secret: false }
}
fn hint(say: Msg, mark: Option<[i64; 4]>) -> Hint {
    Hint { say, mark, done: false }
}

// Buttons as they are called in the app's languages, the more important ones first.
const NEXT: &[&str] = &["Weiter", "Next", "Suivant", "Siguiente", "Avanti", "Avançar", "Próxima", "Seguinte", "Далее", "下一步", "继续"];
const AGREE: &[&str] = &["Ich stimme zu", "Zustimmen", "Akzeptieren", "I agree", "Accept", "Agree", "J'accepte", "J’accepte", "Accepter", "Acepto", "Aceptar", "Accetto", "Accetta", "Concordo", "Aceito", "Aceitar", "Принимаю", "Принять", "我同意", "同意", "接受"];
const SIGN_IN: &[&str] = &["Anmelden", "Einloggen", "Sign in", "Log in", "Login", "Se connecter", "Connexion", "Iniciar sesión", "Acceder", "Accedi", "Fazer login", "Entrar", "Войти", "登录"];
const SKIP: &[&str] = &["Überspringen", "Nicht jetzt", "Skip", "Not now", "Ignorer", "Pas maintenant", "Omitir", "Ahora no", "Salta", "Non ora", "Pular", "Agora não", "Пропустить", "Не сейчас", "跳过", "以后再说"];
const TWO_STEP: &[&str] = &["zwei Schritten", "in zwei Schritt", "2-Step", "Verify it’s you", "Verify it's you", "Bestätige deine Identität", "dass Sie es sind", "deux étapes", "dos pasos", "due passaggi", "duas etapas", "двухэтапн", "两步验证"];
const SETTINGS: &[&str] = &["Einstellungen", "Settings", "Paramètres", "Ajustes", "Impostazioni", "Configurações", "Настройки", "设置"];
const BATTLE: &[&str] = &["kämpfen", "kampf", "battle", "combat", "batalla", "lotta", "battaglia", "batalha", "в бой", "бой", "对战"];

/// The elements of an Android page (uiautomator dump).
pub fn android(page: &str) -> Vec<Bit> {
    let (node, at) = (Regex::new(r"<node [^>]*>").unwrap(), Regex::new(r#"bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]""#).unwrap());
    let get = |n: &str, k: &str| n.split_once(&format!(" {k}=\"")).and_then(|(_, r)| r.split_once('"')).map(|(v, _)| v.replace("&amp;", "&").replace("&apos;", "'").replace("&#39;", "'").trim().to_string()).unwrap_or_default();
    node.find_iter(page)
        .filter_map(|m| {
            let (n, c) = (m.as_str(), at.captures(m.as_str())?);
            let v = |i: usize| c[i].parse::<i64>().unwrap_or(0);
            let text = Some(get(n, "text")).filter(|t| !t.is_empty()).unwrap_or_else(|| get(n, "content-desc"));
            let (field, r) = (get(n, "class").ends_with("EditText"), [v(1), v(2), v(3), v(4)]);
            (r[2] > r[0] && r[3] > r[1] && (field || !text.is_empty())).then(|| Bit { text, at: r, field, secret: get(n, "password") == "true" })
        })
        .collect()
}
fn button<'a>(bits: &'a [Bit], names: &[&str]) -> Option<&'a Bit> {
    names.iter().find_map(|n| bits.iter().find(|b| !b.field && b.text.eq_ignore_ascii_case(n)))
}

/// Signing in to Google. The user types in Android's own window: Orange never sees or enters a password.
pub fn google(bits: &[Bit]) -> Hint {
    if bits.iter().any(|b| TWO_STEP.iter().any(|t| b.text.contains(t))) {
        return hint(msg!("su_phone"), None);
    }
    if let Some(f) = bits.iter().find(|b| b.field) {
        let empty = if f.secret { f.text.is_empty() } else { !f.text.contains('@') && f.text.chars().filter(char::is_ascii_digit).count() < 6 };
        if empty {
            return hint(if f.secret { msg!("su_pass") } else { msg!("su_mail") }, Some(f.at));
        }
    }
    match [AGREE, NEXT, SIGN_IN, SKIP].iter().find_map(|names| button(bits, names)) {
        Some(b) => hint(msg!("su_tap", what = &b.text), Some(b.at)),
        None => hint(msg!("su_follow"), None),
    }
}

/// The game's letters are often misread (h as x, n as u, o as 0), so both sides are compared in a common plain form.
pub fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'x' => 'h', 'u' => 'n', '0' => 'o', '1' | 'l' | '|' => 'i', '’' => '\'', c => c }).collect()
}
/// Signing in to Supercell inside the game, which has no elements, only a picture with text on it.
pub fn game(bits: &[Bit], (w, h): (i64, i64), other: bool) -> Hint {
    let find = |words: &[&str]| words.iter().find_map(|w| bits.iter().find(|b| plain(&b.text).contains(&plain(w))).map(|b| (b, w.to_string())));
    let id = find(&["Supercell ID"]);
    // the lobby has short words at the bottom: its battle button and the tab below it. Tips on the loading screen are whole sentences
    let battle = |b: &Bit| b.at[1] > h * 74 / 100 && b.text.chars().count() <= 14 && BATTLE.iter().any(|w| plain(&b.text).starts_with(&plain(w)));
    if id.is_none() && bits.iter().any(battle) {
        // the wrong account: through the menu, whose list opens above the lobby, to the settings
        let (say, mark) = match find(SETTINGS) {
            _ if !other => (msg!("su_yours"), None),
            Some((b, word)) => (msg!("su_tap", what = word), Some(b.at)),
            None => (msg!("su_menu"), Some(menu_mark((w, h)))),
        };
        return Hint { say, mark, done: true };
    }
    // the loading screen: the game's name at the top, or the percent on the bar at the very bottom
    let percent = |b: &Bit| b.at[1] > h * 9 / 10 && b.at[0] > w / 4 && b.text.trim().strip_suffix('%').is_some_and(|n| n.trim().parse::<u32>().is_ok_and(|n| n <= 100));
    if bits.iter().any(|b| percent(b) || b.at[3] < h / 5 && plain(&b.text).contains("ciash")) {
        return hint(msg!("su_loading"), None);
    }
    if let Some((b, _)) = find(&["code", "código", "codice", "код", "验证码"]) {
        return hint(msg!("su_code"), Some(b.at));
    }
    if let Some((b, _)) = find(&["e-mail", "email", "correo", "почт", "邮箱"]) {
        return hint(msg!("su_mail"), Some(b.at));
    }
    match find(SIGN_IN).or(id).or_else(|| find(NEXT)).or_else(|| find(AGREE)) {
        Some((b, word)) => hint(msg!("su_tap", what = word), Some(b.at)),
        None => hint(msg!("su_follow"), None),
    }
}
/// The player's tag and the middle of where it stands. Tags only use 14 characters, so letters that look alike can be told apart.
pub fn tag_in(bits: &[Bit]) -> Option<(String, (i64, i64))> {
    bits.iter().find_map(|b| {
        let (before, rest) = b.text.split_once('#')?;
        let word = rest.trim().split(' ').next()?;
        let t: String = word.to_uppercase().chars().map(|c| match c { 'O' | 'D' => '0', 'B' => '8', 'Z' => '2', 'I' | '1' => 'L', '6' => 'G', 'S' => '9', c => c }).collect();
        let tag = crate::trophies::norm_tag(&t).filter(|t| (5..=11).contains(&t.len()))?;
        // the line may hold more than the tag
        let (all, from, len) = (b.text.chars().count() as i64, before.chars().count() as i64, word.chars().count() as i64 + 1);
        Some((tag, (b.at[0] + (b.at[2] - b.at[0]) * (2 * from + len) / (2 * all), (b.at[1] + b.at[3]) / 2)))
    })
}
/// The lobby's menu button, for "this is not my account".
fn menu_mark((w, h): (i64, i64)) -> [i64; 4] {
    [w * 855 / 1000, h * 104 / 1000, w * 965 / 1000, h * 153 / 1000]
}

// ---------------------------------------------------------------- pictures, with what Windows brings along
fn decode(png: &[u8]) -> windows::core::Result<(BitmapDecoder, (i64, i64))> {
    let s = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&s)?;
    w.WriteBytes(png)?;
    w.StoreAsync()?.join()?;
    w.DetachStream()?;
    s.Seek(0)?;
    let d = BitmapDecoder::CreateAsync(&s)?.join()?;
    let size = (d.PixelWidth()? as i64, d.PixelHeight()? as i64);
    Ok((d, size))
}
/// Every line of text in a picture.
pub fn read(png: &[u8]) -> windows::core::Result<(Vec<Bit>, (i64, i64))> {
    read_at(png, 1)
}
/// The same with the picture enlarged so many times; the places stay those of the picture.
pub fn read_at(png: &[u8], times: i64) -> windows::core::Result<(Vec<Bit>, (i64, i64))> {
    let (d, size) = decode(png)?;
    let t = BitmapTransform::new()?;
    t.SetScaledWidth((size.0 * times) as u32)?;
    t.SetScaledHeight((size.1 * times) as u32)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let bmp = d.GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?;
    let mut bits = lines(&bmp)?;
    bits.iter_mut().for_each(|b| b.at = b.at.map(|v| v / times));
    Ok((bits, size))
}
/// The same for raw pixels (blue, green, red, alpha).
pub fn read_pixels(px: &[u8], w: i32, h: i32) -> windows::core::Result<Vec<Bit>> {
    let d = DataWriter::new()?;
    d.WriteBytes(px)?;
    lines(&SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&d.DetachBuffer()?, BitmapPixelFormat::Bgra8, w, h, BitmapAlphaMode::Premultiplied)?)
}
fn lines(bmp: &SoftwareBitmap) -> windows::core::Result<Vec<Bit>> {
    let mut out = vec![];
    for line in OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(bmp)?.join()?.Lines()? {
        let mut r = [f32::MAX, f32::MAX, 0.0, 0.0];
        for w in line.Words()? {
            let b = w.BoundingRect()?;
            r = [r[0].min(b.X), r[1].min(b.Y), r[2].max(b.X + b.Width), r[3].max(b.Y + b.Height)];
        }
        out.push(Bit { text: line.Text()?.to_string(), at: r.map(|v| v as i64), field: false, secret: false });
    }
    Ok(out)
}
/// The screen as a small JPEG for the page.
fn small(png: &[u8]) -> windows::core::Result<(String, (i64, i64))> {
    let (d, (w, h)) = decode(png)?;
    let t = BitmapTransform::new()?;
    let (sw, sh) = (540u32, (540 * h / w.max(1)) as u32);
    t.SetScaledWidth(sw)?;
    t.SetScaledHeight(sh)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let px = d.GetPixelDataTransformedAsync(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Ignore, &t, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?.DetachPixelData()?;
    let s = InMemoryRandomAccessStream::new()?;
    let e = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &s)?.join()?;
    e.SetPixelData(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Ignore, sw, sh, 96.0, 96.0, &px)?;
    e.FlushAsync()?.join()?;
    let (n, r) = (s.Size()? as u32, DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?);
    r.LoadAsync(n)?.join()?;
    let mut b = vec![0u8; n as usize];
    r.ReadBytes(&mut b)?;
    Ok((format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)), (w, h)))
}

/// Picture of the phone, the next step and where it is. `step`: 2 Google, 3 the shop, 4 the game.
pub fn now(emu: &Emulator, step: usize, other: bool) -> Value {
    let Some(png) = emu.screenshot() else { return Value::Null };
    let Ok((pic, size)) = small(&png) else { return Value::Null };
    let h = match step {
        2 => google(&android(&emu.page().unwrap_or_default())),
        4 => match read(&png) {
            Ok((bits, _)) => game(&bits, size, other),
            Err(_) => hint(msg!("su_follow"), None),
        },
        _ => hint(msg!("su_game"), None),
    };
    json!({"pic": pic, "w": size.0, "h": size.1, "say": h.say, "mark": h.mark, "done": h.done})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(class: &str, text: &str, more: &str) -> String {
        format!(r#"<node index="0" text="{text}" class="android.widget.{class}" content-desc="" {more} bounds="[60,900][1020,1040]" />"#)
    }
    fn say(page: &str) -> (String, String) {
        let h = google(&android(page));
        (h.say.k, h.say.a.get("what").and_then(|w| w.as_str()).unwrap_or("").to_string())
    }

    #[test]
    fn google_is_explained_step_by_step() {
        let next = node("Button", "Weiter", "");
        assert_eq!(say(&(node("EditText", "", r#"password="false""#) + &next)).0, "su_mail");
        assert_eq!(say(&(node("EditText", "a@example.org", r#"password="false""#) + &next)), ("su_tap".into(), "Weiter".into()));
        assert_eq!(say(&(node("EditText", "", r#"password="true""#) + &next)).0, "su_pass");
        assert_eq!(say(&(node("EditText", "••••", r#"password="true""#) + &next)), ("su_tap".into(), "Weiter".into()));
        assert_eq!(say(&node("TextView", "Bestätigung in zwei Schritten", "")).0, "su_phone");
        assert_eq!(say(&(next + &node("Button", "Ich stimme zu", ""))), ("su_tap".into(), "Ich stimme zu".into()));
        assert_eq!(say(&node("ProgressBar", "", "")).0, "su_follow");
    }

    #[test]
    fn supercell_is_explained_step_by_step() {
        let at = |t: &str, y: i64| bit(t, [300, y, 780, y + 60]);
        let say = |bits: &[Bit]| { let h = game(bits, (1080, 2340), false); (h.say.k, h.say.a.get("what").and_then(|w| w.as_str()).unwrap_or("").to_string(), h.mark.is_some()) };
        assert_eq!(say(&[at("Supercell ID", 700), at("ANMeIdeu", 1200)]), ("su_tap".into(), "Anmelden".into(), true));
        assert_eq!(say(&[at("Supercell ID", 700), at("E-Mail", 1000), at("Weiter", 1200)]).0, "su_mail");
        assert_eq!(say(&[at("Gib den Code ein", 1000)]).0, "su_code");
        assert_eq!(say(&[at("77%", 2260), at("Kampfbanner mit deinen Abzeichen!", 2110)]).0, "su_loading");
        assert_eq!(say(&[at("KaMpf", 2294)]).0, "su_yours");
        let wrong = |bits: &[Bit]| game(bits, (1080, 2340), true).say.k;
        assert_eq!((wrong(&[at("KaMpf", 2294)]), wrong(&[at("KaMpf", 2294), at("EinsteIlungen", 700)])), ("su_menu".into(), "su_tap".into()));
        assert_eq!(tag_in(&[at("KhyheIistron", 900), at("#2PYO8 VQ", 1010)]).map(|t| t.0).as_deref(), Some("2PY08"));
        assert_eq!(tag_in(&[bit("Tag: #2PY0LQGJ", [100, 1000, 380, 1040])]), Some(("2PY0LQGJ".into(), (290, 1020))));
        assert_eq!(tag_in(&[at("Platz #1", 900)]), None);
    }

    #[test]
    fn real_screens_of_the_game() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/menues");
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let (bits, size) = read(&std::fs::read(&f).unwrap()).unwrap();
            let (h, name) = (game(&bits, size, false), f.file_name().unwrap().to_string_lossy().into_owned());
            if std::env::var_os("SHOW").is_some() {
                println!("{name}: {:?}\n   {:?}", (h.say.k.as_str(), &h.say.a, h.done), bits.iter().map(|b| (b.text.as_str(), b.at)).collect::<Vec<_>>());
            }
            assert_eq!((h.done, h.say.k == "su_loading"), (name == "menu.png", name == "u_1796995328.jpg"), "{name}");
        }
    }
}
