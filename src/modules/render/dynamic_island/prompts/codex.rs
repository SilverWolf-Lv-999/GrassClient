use super::{Answer, Event, Form, Request};
use crate::utility::{drawing_utility::shell_icon, sound_utility::media_thread};
use anyhow::{Result, ensure};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Threading::{
                GetCurrentThreadId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::{BSTR, PWSTR, w},
};

struct Composer {
    window: HWND,
    path: OsString,
    group: IUIAutomationElement,
}

struct Card {
    element: IUIAutomationElement,
    form: Form,
    choices: Vec<IUIAutomationElement>,
    input: IUIAutomationElement,
    send: IUIAutomationElement,
}

fn controls(
    ui: &IUIAutomation,
    parent: &IUIAutomationElement,
) -> Result<Vec<IUIAutomationElement>> {
    unsafe {
        let list = parent.FindAll(TreeScope_Children, &ui.ControlViewCondition()?)?;
        Ok((0..list.Length()?)
            .map(|i| list.GetElement(i))
            .collect::<windows::core::Result<_>>()?)
    }
}

impl Composer {
    fn find(ui: &IUIAutomation) -> Result<Self> {
        unsafe {
            for title in [w!("ChatGPT"), w!("Codex")] {
                let Ok(window) = FindWindowExW(None, None, w!("Chrome_WidgetWin_1"), title) else {
                    continue;
                };
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
                let mut path = [0u16; 1024];
                let mut length = path.len() as u32;
                let result = QueryFullProcessImageNameW(
                    process,
                    Default::default(),
                    PWSTR(path.as_mut_ptr()),
                    &mut length,
                );
                let _ = CloseHandle(process);
                result?;
                let path = OsString::from_wide(&path[..length as usize]);
                let lower = path.to_string_lossy().to_lowercase();
                if !lower.contains("\\openai.codex_")
                    || !(lower.ends_with("\\app\\chatgpt.exe")
                        || lower.ends_with("\\app\\codex.exe"))
                {
                    continue;
                }
                let root = ui.ElementFromHandle(window)?;
                let edits = root.FindAll(
                    TreeScope_Descendants,
                    &ui.CreatePropertyCondition(
                        UIA_ControlTypePropertyId,
                        &UIA_EditControlTypeId.0.into(),
                    )?,
                )?;
                let walker = ui.ControlViewWalker()?;
                for i in (0..edits.Length()?).rev() {
                    let edit = edits.GetElement(i)?;
                    if !edit
                        .CurrentClassName()?
                        .display()
                        .to_string()
                        .contains("ProseMirror")
                    {
                        continue;
                    }
                    let group = walker.GetParentElement(&edit)?;
                    if group
                        .CurrentClassName()?
                        .display()
                        .to_string()
                        .split_whitespace()
                        .any(|s| s == "contents")
                    {
                        return Ok(Self {
                            window,
                            path,
                            group,
                        });
                    }
                }
            }
        }
        anyhow::bail!("Codex composer unavailable")
    }

    fn cards(&self, ui: &IUIAutomation) -> Result<Vec<Card>> {
        unsafe {
            ensure!(IsWindow(Some(self.window)).as_bool());
            let mut cards = Vec::new();
            let mut connected = false;
            for el in controls(ui, &self.group)? {
                let class = el.CurrentClassName()?.display().to_string();
                connected |= class.contains("ProseMirror");
                if class.contains("@container/request-card")
                    && let Ok(card) = Card::read(ui, el)
                {
                    cards.push(card);
                }
            }
            ensure!(connected);
            Ok(cards)
        }
    }
}

impl Card {
    fn read(ui: &IUIAutomation, element: IUIAutomationElement) -> Result<Self> {
        unsafe {
            let mut lines = Vec::new();
            let mut choices = Vec::new();
            let mut input = None;
            let mut send = None;
            let mut skip = false;
            for el in controls(ui, &element)? {
                let kind = el.CurrentControlType()?;
                let name = el.CurrentName()?.display().to_string();
                if kind == UIA_TextControlTypeId {
                    lines.push(name);
                } else if kind == UIA_GroupControlTypeId {
                    for option in controls(ui, &el)? {
                        if option.CurrentControlType()? == UIA_RadioButtonControlTypeId {
                            choices.push(option);
                        }
                    }
                } else if kind == UIA_EditControlTypeId
                    && !el.CurrentIsPassword()?.as_bool()
                    && el
                        .CurrentClassName()?
                        .display()
                        .to_string()
                        .contains("ProseMirror")
                {
                    input = Some((name, el));
                } else if kind == UIA_ButtonControlTypeId {
                    match name.as_str() {
                        "跳过" | "Skip" => skip = true,
                        "发送" | "提交" | "Send" | "Submit" | "下一步" | "Next" => {
                            send = Some((name, el))
                        }
                        _ => {}
                    }
                }
            }
            ensure!(
                skip && lines.len() >= 2
                    && (lines[0].starts_with("问题") || lines[0].starts_with("Question"))
            );
            let (placeholder, input) =
                input.ok_or_else(|| anyhow::anyhow!("Missing reply input"))?;
            let (submit, send) = send.ok_or_else(|| anyhow::anyhow!("Missing send button"))?;
            let form = Form {
                question: lines[1..].join("\n"),
                choices: choices
                    .iter()
                    .map(|el| el.CurrentName().map(|n| n.display().to_string()))
                    .collect::<windows::core::Result<_>>()?,
                placeholder: Some(placeholder),
                submit,
            };
            Ok(Self {
                element,
                form,
                choices,
                input,
                send,
            })
        }
    }

    fn same(&self, ui: &IUIAutomation, other: &Self) -> bool {
        self.form.question == other.form.question
            && self.form.choices == other.form.choices
            && self.form.submit == other.form.submit
            && unsafe {
                ui.CompareElements(&self.element, &other.element)
                    .is_ok_and(|v| v.as_bool())
            }
    }

    fn respond(&self, ui: &IUIAutomation, answer: Answer) -> Result<()> {
        unsafe {
            let card = Self::read(ui, self.element.clone())?;
            ensure!(self.same(ui, &card));
            let editor = card
                .input
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)?;
            let draft = editor.CurrentValue()?.display().to_string();
            match &answer {
                Answer::Choice(i) => {
                    ensure!(draft.trim().is_empty() && *i < card.choices.len());
                    let radio = &card.choices[*i];
                    if !radio
                        .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                            UIA_SelectionItemPatternId,
                        )?
                        .CurrentIsSelected()?
                        .as_bool()
                    {
                        radio
                            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                            .Invoke()?;
                    }
                }
                Answer::Text(text) => {
                    ensure!(
                        !text.trim().is_empty()
                            && (draft.trim().is_empty() || draft.trim() == text.trim())
                    );
                    card.input.SetFocus()?;
                    editor.SetValue(&BSTR::from(text.as_str()))?;
                }
            }
            for _ in 0..10 {
                std::thread::sleep(Duration::from_millis(45));
                let current = Self::read(ui, self.element.clone())?;
                ensure!(self.same(ui, &current));
                let value = current
                    .input
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)?
                    .CurrentValue()?
                    .display()
                    .to_string();
                let selected = match &answer {
                    Answer::Choice(i) => {
                        value.trim().is_empty()
                            && current.choices[*i]
                                .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                                    UIA_SelectionItemPatternId,
                                )?
                                .CurrentIsSelected()?
                                .as_bool()
                    }
                    Answer::Text(text) => {
                        value.trim() == text.trim()
                            && current.choices.iter().all(|el| {
                                el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                                    UIA_SelectionItemPatternId,
                                )
                                .and_then(|p| p.CurrentIsSelected())
                                .is_ok_and(|selected| !selected.as_bool())
                            })
                    }
                };
                if selected && current.send.CurrentIsEnabled()?.as_bool() {
                    current
                        .send
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                        .Invoke()?;
                    return Ok(());
                }
            }
            anyhow::bail!("Reply was not accepted")
        }
    }
}

pub(super) fn listen() -> (Receiver<Event>, Sender<()>) {
    let thread = unsafe { GetCurrentThreadId() };
    let (output, events) = mpsc::channel();
    let (keep, stop) = mpsc::channel();
    media_thread("Grass-Codex", move || {
        let Ok(ui) = (unsafe {
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        }) else {
            return;
        };
        let notify = |event| {
            if output.send(event).is_ok() {
                unsafe {
                    let _ =
                        PostThreadMessageW(thread, WM_NULL, Default::default(), Default::default());
                }
            }
        };
        let (reply, answers) = mpsc::channel();
        let mut composer = None;
        let mut active: Vec<(u64, Card)> = Vec::new();
        let mut next = 0;
        while matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
            if composer.is_none() {
                composer = Composer::find(&ui).ok();
            }
            let cards = composer.as_ref().and_then(|c| c.cards(&ui).ok());
            if cards.is_none() {
                composer = None;
            }
            let cards = cards.unwrap_or_default();
            active.retain(|(id, card)| {
                if cards.iter().any(|c| card.same(&ui, c)) {
                    return true;
                }
                notify(Event::Remove(*id));
                false
            });
            for card in cards {
                if active.len() >= 3 || active.iter().any(|(_, c)| card.same(&ui, c)) {
                    continue;
                }
                next += 1;
                notify(Event::Show(Request {
                    id: next,
                    app: "Codex".into(),
                    icon: shell_icon(&composer.as_ref().unwrap().path),
                    form: card.form.clone(),
                    reply: reply.clone(),
                }));
                active.push((next, card));
            }
            let wait = if composer.is_some() { 500 } else { 3500 };
            if let Ok((id, answer)) = answers.recv_timeout(Duration::from_millis(wait))
                && let Some((_, card)) = active.iter().find(|(key, _)| *key == id)
            {
                if card.respond(&ui, answer).is_ok() {
                    let mut dismissed = false;
                    for _ in 0..10 {
                        std::thread::sleep(Duration::from_millis(100));
                        if !Card::read(&ui, card.element.clone()).is_ok_and(|c| card.same(&ui, &c))
                        {
                            dismissed = true;
                            break;
                        }
                    }
                    if dismissed {
                        continue;
                    }
                }
                notify(Event::Failed(id));
            }
        }
    });
    (events, keep)
}
