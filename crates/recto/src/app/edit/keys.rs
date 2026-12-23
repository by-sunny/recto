use super::objects::Picked;
use crate::app::Recto;
use crate::chrome::{Mode, Tool};
use crate::controls::Control;
use crate::keys::main_key;
use crate::markup::beads::EditControl;
use crate::printing::PrintControl;
use gpui::{App, Context, Div, FocusHandle, KeyBinding, Window, actions, prelude::*};
use recto_edit::MarkupStyle;
use recto_text::{Selection, TextLayer};

actions!(
    recto_edit,
    [
        Undo,
        Redo,
        Save,
        SaveAs,
        SaveCopy,
        RemoveObject,
        OpenObject,
        NudgeLeft,
        NudgeRight,
        NudgeUp,
        NudgeDown,
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        GrowObject,
        ShrinkObject,
        PressButton,
        NextOption,
        PreviousOption,
        LeaveField,
        Highlight,
        Underline,
        StrikeOut,
        Squiggle,
        DrawFreely,
        WriteText,
        AddNote,
        Sign,
        PlaceHere,
        LongerRight,
        LongerLeft,
        LongerDown,
        LongerUp,
    ]
);

const DIALOG: &str = "RectoDialog";
const OUTSIDE_FIELDS: &str = "Pages && !FormButton && !LockedField";
const NUDGE: f32 = 1.0;
const FAR_NUDGE: f32 = 10.0;

pub(crate) fn bind_keys(cx: &mut App) {
    let window = Some(crate::actions::WINDOW);
    let letters = Some(OUTSIDE_FIELDS);
    let picked = Some("Picked");
    let button = Some("FormButton");
    let selection = Some("TextSelection");
    let placing = Some("Placing");
    let dialog = Some(DIALOG);
    cx.bind_keys([
        KeyBinding::new("escape", crate::actions::Escape, dialog),
        KeyBinding::new("tab", crate::actions::FocusNext, dialog),
        KeyBinding::new("shift-tab", crate::actions::FocusPrevious, dialog),
        KeyBinding::new(main_key!("z"), Undo, window),
        KeyBinding::new(main_key!("shift-z"), Redo, window),
        KeyBinding::new(main_key!("y"), Redo, window),
        KeyBinding::new(main_key!("s"), Save, window),
        KeyBinding::new(main_key!("shift-s"), SaveAs, window),
        KeyBinding::new("h", Highlight, letters),
        KeyBinding::new("u", Underline, letters),
        KeyBinding::new("k", StrikeOut, letters),
        KeyBinding::new("w", Squiggle, letters),
        KeyBinding::new("d", DrawFreely, letters),
        KeyBinding::new("t", WriteText, letters),
        KeyBinding::new("n", AddNote, letters),
        KeyBinding::new("s", Sign, letters),
        KeyBinding::new("enter", PlaceHere, placing),
        KeyBinding::new("shift-right", LongerRight, selection),
        KeyBinding::new("shift-left", LongerLeft, selection),
        KeyBinding::new("shift-down", LongerDown, selection),
        KeyBinding::new("shift-up", LongerUp, selection),
        KeyBinding::new("delete", RemoveObject, picked),
        KeyBinding::new("backspace", RemoveObject, picked),
        KeyBinding::new("enter", OpenObject, picked),
        KeyBinding::new("left", NudgeLeft, picked),
        KeyBinding::new("right", NudgeRight, picked),
        KeyBinding::new("up", NudgeUp, picked),
        KeyBinding::new("down", NudgeDown, picked),
        KeyBinding::new("shift-left", MoveLeft, picked),
        KeyBinding::new("shift-right", MoveRight, picked),
        KeyBinding::new("shift-up", MoveUp, picked),
        KeyBinding::new("shift-down", MoveDown, picked),
        KeyBinding::new("+", GrowObject, picked),
        KeyBinding::new("=", GrowObject, picked),
        KeyBinding::new("-", ShrinkObject, picked),
        KeyBinding::new("space", PressButton, button),
        KeyBinding::new("enter", PressButton, button),
        KeyBinding::new("down", NextOption, button),
        KeyBinding::new("right", NextOption, button),
        KeyBinding::new("up", PreviousOption, button),
        KeyBinding::new("left", PreviousOption, button),
        KeyBinding::new("up", crate::actions::MenuUp, Some(super::forms::CHOICES)),
        KeyBinding::new(
            "down",
            crate::actions::MenuDown,
            Some(super::forms::CHOICES),
        ),
    ]);
}

impl Recto {
    pub(in crate::app) fn pages_context(&self) -> &'static str {
        if self.is_presenting() {
            crate::actions::STAGE
        } else if self.is_writing() {
            "PagesWritten"
        } else if self.desk.picked.as_ref().is_some_and(Picked::is_editable) {
            "Pages Picked"
        } else if self.desk.form.active.is_some() {
            "Pages FormButton"
        } else if self.desk.form.has_refused {
            "Pages LockedField"
        } else if self.has_selection() {
            "Pages TextSelection"
        } else if self.mode == Mode::Markup
            && matches!(self.tool, Tool::Text | Tool::Note | Tool::Signature)
        {
            "Pages Placing"
        } else {
            crate::actions::PAGES
        }
    }

    pub(in crate::app) fn window_context(&self) -> &'static str {
        if self.waits_for_an_answer() {
            DIALOG
        } else {
            crate::actions::WINDOW
        }
    }

    pub(in crate::app) fn is_within_reach(&self, control: Control) -> bool {
        if matches!(control, Control::Window(_)) {
            true
        } else if self.is_asking() {
            matches!(control, Control::Edit(EditControl::Answer(_)))
        } else if self.is_signing() {
            matches!(
                control,
                Control::Edit(
                    EditControl::SignatureWay(_)
                        | EditControl::ClearSignature
                        | EditControl::ChooseSignaturePicture
                        | EditControl::RememberSignature
                        | EditControl::PlaceSignature
                        | EditControl::CancelSignature
                )
            )
        } else if self.is_choosing_print() {
            matches!(control, Control::Print(own) if own != PrintControl::Stop)
        } else {
            true
        }
    }

    pub(in crate::app) fn focus_of_dialog(&self, cx: &App) -> Option<FocusHandle> {
        self.focus_of_question()
            .or_else(|| self.focus_of_signing(cx))
            .or_else(|| self.focus_of_print_card())
    }

    fn has_selection(&self) -> bool {
        self.current_tab()
            .and_then(super::super::Tab::reader)
            .is_some_and(|reader| reader.selection.is_some())
    }

    pub(in crate::app) fn listen_to_edits(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(cx.listener(|app, _: &Undo, _, cx| app.undo(cx)))
            .on_action(cx.listener(|app, _: &Redo, _, cx| app.redo(cx)))
            .on_action(cx.listener(|app, _: &Save, window, cx| app.save_current(window, cx)))
            .on_action(cx.listener(|app, _: &SaveAs, window, cx| app.save_as(window, cx)))
            .on_action(cx.listener(|app, _: &SaveCopy, window, cx| app.save_copy(window, cx)))
            .on_action(cx.listener(|app, _: &RemoveObject, _, cx| {
                app.remove_picked(cx);
            }))
            .on_action(cx.listener(|app, _: &OpenObject, window, cx| app.open_picked(window, cx)))
            .on_action(cx.listener(|app, _: &NudgeLeft, _, cx| app.nudge(-NUDGE, 0.0, cx)))
            .on_action(cx.listener(|app, _: &NudgeRight, _, cx| app.nudge(NUDGE, 0.0, cx)))
            .on_action(cx.listener(|app, _: &NudgeUp, _, cx| app.nudge(0.0, -NUDGE, cx)))
            .on_action(cx.listener(|app, _: &NudgeDown, _, cx| app.nudge(0.0, NUDGE, cx)))
            .on_action(cx.listener(|app, _: &MoveLeft, _, cx| app.nudge(-FAR_NUDGE, 0.0, cx)))
            .on_action(cx.listener(|app, _: &MoveRight, _, cx| app.nudge(FAR_NUDGE, 0.0, cx)))
            .on_action(cx.listener(|app, _: &MoveUp, _, cx| app.nudge(0.0, -FAR_NUDGE, cx)))
            .on_action(cx.listener(|app, _: &MoveDown, _, cx| app.nudge(0.0, FAR_NUDGE, cx)))
            .on_action(cx.listener(|app, _: &GrowObject, window, cx| {
                app.scale_picked(true, window, cx);
            }))
            .on_action(cx.listener(|app, _: &ShrinkObject, window, cx| {
                app.scale_picked(false, window, cx);
            }))
            .on_action(cx.listener(|app, _: &PressButton, _, cx| {
                app.use_active_button(cx);
            }))
            .on_action(cx.listener(|app, _: &NextOption, _, cx| {
                app.step_radio(true, cx);
            }))
            .on_action(cx.listener(|app, _: &PreviousOption, _, cx| {
                app.step_radio(false, cx);
            }))
            .on_action(cx.listener(|app, _: &LeaveField, window, cx| {
                app.leave_field(window, cx);
            }))
            .on_action(cx.listener(|app, _: &Highlight, window, cx| {
                app.mark_or_pick(MarkupStyle::Highlight, window, cx);
            }))
            .on_action(cx.listener(|app, _: &Underline, window, cx| {
                app.mark_or_pick(MarkupStyle::Underline, window, cx);
            }))
            .on_action(cx.listener(|app, _: &StrikeOut, window, cx| {
                app.mark_or_pick(MarkupStyle::StrikeOut, window, cx);
            }))
            .on_action(cx.listener(|app, _: &Squiggle, window, cx| {
                app.mark_or_pick(MarkupStyle::Squiggly, window, cx);
            }))
            .on_action(cx.listener(|app, _: &DrawFreely, window, cx| {
                app.take_tool(Tool::Draw, window, cx);
            }))
            .on_action(cx.listener(|app, _: &WriteText, window, cx| {
                app.take_tool(Tool::Text, window, cx);
            }))
            .on_action(cx.listener(|app, _: &AddNote, window, cx| {
                app.take_tool(Tool::Note, window, cx);
            }))
            .on_action(cx.listener(|app, _: &Sign, window, cx| {
                app.take_tool(Tool::Signature, window, cx);
            }))
            .on_action(cx.listener(|app, _: &PlaceHere, window, cx| {
                app.place_in_view(window, cx);
            }))
            .on_action(cx.listener(|app, _: &LongerRight, _, cx| app.lengthen(1, false, cx)))
            .on_action(cx.listener(|app, _: &LongerLeft, _, cx| app.lengthen(-1, false, cx)))
            .on_action(cx.listener(|app, _: &LongerDown, _, cx| app.lengthen(1, true, cx)))
            .on_action(cx.listener(|app, _: &LongerUp, _, cx| app.lengthen(-1, true, cx)))
    }

    fn nudge(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        self.nudge_picked(x, y, cx);
    }

    fn take_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_document() {
            return;
        }
        self.hide_controls(false, cx);
        self.set_mode(Mode::Markup, window, cx);
        self.pick_tool(tool, window, cx);
    }

    fn mark_or_pick(&mut self, style: MarkupStyle, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_selection() {
            if style == MarkupStyle::Highlight {
                let shade = self.desk.shade_of(Tool::Highlight);
                self.highlight_selection(shade, cx);
            } else {
                self.mark_selection_with(style, cx);
            }
            return;
        }
        if style == MarkupStyle::Highlight {
            self.take_tool(Tool::Highlight, window, cx);
        } else {
            self.desk.line = style;
            self.take_tool(Tool::Underline, window, cx);
            self.close_tray(cx);
        }
    }

    fn lengthen(&mut self, step: isize, by_line: bool, cx: &mut Context<Self>) {
        self.hide_selection_bar(cx);
        self.with_reader(|reader| {
            let Some(selection) = &reader.selection else {
                return;
            };
            let (start, end) = (selection.start(), selection.end());
            let Some(layer) = reader.texts.get_if_ready(end.page) else {
                return;
            };
            if start.page != end.page {
                return;
            }
            let end = moved_offset(&layer, end.offset, step, by_line);
            if end > start.offset {
                reader.selection = Some(Selection::of_range(start.page, start.offset..end));
            }
        });
        cx.notify();
    }
}

fn moved_offset(layer: &TextLayer, offset: usize, step: isize, by_line: bool) -> usize {
    if !by_line {
        return offset.saturating_add_signed(step).min(layer.len());
    }
    let own = layer.line_around(offset.saturating_sub(1));
    let target = if step > 0 {
        layer.line_around(own.end.min(layer.len().saturating_sub(1)))
    } else {
        layer.line_around(own.start.saturating_sub(1))
    };
    let column = offset.saturating_sub(own.start);
    (target.start + column).min(target.end).max(target.start)
}
