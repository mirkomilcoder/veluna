//! Files dragged over the buddy: it opens its mouth, and eats them.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::{HWND, POINTL},
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget,
                IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
    core::{Ref, Result, implement},
};

use super::{Input, push_input};

const FORMAT: FORMATETC = FORMATETC {
    cfFormat: CF_HDROP.0,
    ptd: std::ptr::null_mut(),
    dwAspect: DVASPECT_CONTENT.0,
    lindex: -1,
    tymed: TYMED_HGLOBAL.0 as u32,
};

#[implement(IDropTarget)]
struct Mouth(std::cell::Cell<bool>);

/// Lets files be dropped on `window`; ended by `RevokeDragDrop`.
pub fn open(window: HWND) -> Result<()> {
    let mouth: IDropTarget = Mouth(std::cell::Cell::new(false)).into();
    // SAFETY: OLE is initialized on this thread and keeps its own reference.
    unsafe { RegisterDragDrop(window, &mouth) }
}

fn files(data: &IDataObject) -> Vec<PathBuf> {
    let mut files = Vec::new();
    // SAFETY: The medium is released after its names are copied.
    unsafe {
        let Ok(mut medium) = data.GetData(&FORMAT) else {
            return files;
        };
        let list = HDROP(medium.u.hGlobal.0);
        for index in 0..DragQueryFileW(list, u32::MAX, None).min(64) {
            let mut name = vec![0; DragQueryFileW(list, index, None) as usize + 1];
            let length = DragQueryFileW(list, index, Some(&mut name)) as usize;
            files.push(PathBuf::from(String::from_utf16_lossy(&name[..length])));
        }
        ReleaseStgMedium(&mut medium);
    }
    files
}

impl IDropTarget_Impl for Mouth_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: A live data object and OLE's out-parameter.
        let edible = data
            .as_ref()
            .is_some_and(|data| unsafe { data.QueryGetData(&FORMAT) }.is_ok());
        self.0.set(edible);
        if edible {
            push_input(Input::FilesOver(true));
        }
        unsafe {
            *effect = if edible {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            }
        };
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        _at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: OLE's out-parameter.
        unsafe {
            *effect = if self.0.get() {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        push_input(Input::FilesOver(false));
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        push_input(Input::FilesOver(false));
        let files = data.as_ref().map(files).unwrap_or_default();
        // SAFETY: OLE's out-parameter. Never a move: the file stays.
        unsafe {
            *effect = if files.is_empty() {
                DROPEFFECT_NONE
            } else {
                DROPEFFECT_COPY
            }
        };
        if !files.is_empty() {
            push_input(Input::Fed(files));
        }
        Ok(())
    }
}
