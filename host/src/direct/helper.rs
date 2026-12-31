//! Objects name helpers by number. Only the linker needs their addresses
//! in this process. The numbering is local to one compiler build.
use super::{runtime, stack};

macro_rules! helpers {
    ($($(#[$attr:meta])* $name:ident => $function:path,)*) => {
        #[repr(u8)]
        #[derive(Clone, Copy)]
        pub(super) enum Helper {
            $($(#[$attr])* $name,)*
        }

        impl Helper {
            pub(super) fn from_id(id: u8) -> Option<Self> {
                const ALL: &[Helper] = &[$($(#[$attr])* Helper::$name,)*];
                ALL.get(id as usize).copied()
            }

            pub(super) fn address(self) -> usize {
                match self {
                    $($(#[$attr])* Self::$name => $function as *const () as usize,)*
                }
            }
        }
    };
}

helpers! {
    Assign => runtime::assign,
    MoveText => runtime::move_text,
    MoveBuffer => runtime::move_buffer,
    Retain => runtime::retain,
    FromInt => runtime::from_int,
    Encode => runtime::encode,
    FromFloat => runtime::from_float,
    Fixed => runtime::fixed,
    Len => runtime::len,
    Equal => runtime::equal,
    Less => runtime::less,
    Concat => runtime::concat,
    Slice => runtime::slice,
    ByteAt => runtime::byte_at,
    Join => runtime::join,
    ReadFloat => runtime::read_float,
    Remainder => runtime::remainder,
    Whole => runtime::whole,
    Empty => runtime::empty,
    Length => runtime::length,
    Element => runtime::element,
    Swap => runtime::swap,
    CopyList => runtime::copy_list,
    Erase => runtime::erase,
    Push => runtime::push,
    EmptyMap => runtime::empty_map,
    Insert => runtime::insert,
    Has => runtime::has,
    Index => runtime::index,
    Get => runtime::get,
    Remove => runtime::remove,
    Next => runtime::next,
    Key => runtime::key,
    Print => runtime::print,
    ReadInput => runtime::read_input,
    ReadFile => runtime::read_file,
    CreateFile => runtime::create_file,
    OverwriteFile => runtime::overwrite_file,
    RunProgram => runtime::run_program,
    ProgramText => runtime::program_text,
    Enter => stack::enter,
    Site => runtime::site,
    #[cfg(debug_assertions)]
    CheckEmpty => check_empty,
}

#[cfg(debug_assertions)]
extern "C" fn check_empty(handle: usize) {
    assert_eq!(handle, 0, "temporary still owns a value");
}
