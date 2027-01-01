//! Public calls on built-in types. Some are compiler operations, others use
//! `built_ins.sg`. Only the names below are available to a Sugu program.

// Each name produces both a signature for the CLI and a case the checker
// must handle. Internal operations have no public name or signature.
macro_rules! functions {
    ($($owner:ident {
        $(internal $private:ident;)*
        $($(#[doc = $doc:literal])+ $case:ident => $name:ident $params:literal;)+
    })+) => {
        $(
            #[derive(PartialEq, Eq)]
            pub(crate) enum $owner { $($private,)* $($case),+ }

            impl $owner {
                pub(crate) fn lookup(name: &str) -> Option<Self> {
                    match name {
                        $(stringify!($name) => Some(Self::$case),)+
                        _ => None,
                    }
                }
            }
        )+

        /// The signatures and documentation for `sugu interface TYPE`.
        pub fn interface(owner: &str, docs: bool) -> Option<std::string::String> {
            let entries: &[(&str, &str)] = match owner {
                $(stringify!($owner) => &[$((
                    concat!($("///", $doc, "\n",)+),
                    concat!("fn ", stringify!($name), $params, "\n"),
                )),+],)+
                _ => return None,
            };
            let mut text = format!("// {owner}\n");
            for (i, (comment, signature)) in entries.iter().enumerate() {
                if i > 0 {
                    text.push('\n');
                }
                if docs {
                    text.push_str(comment);
                }
                text.push_str(signature);
            }
            Some(text)
        }
    };
}

functions! {
    Array {
        internal Swap;
        /// The number of elements.
        Len => len "(array: &Array<T>) -> Int";
        /// Adds one element at the end.
        Push => push "(array: &mut Array<T>, value: T)";
        /// Adds a copy of each element of more at the end. Requires copyable elements.
        Append => append "(array: &mut Array<T>, more: &Array<T>)";
        /// Inserts at a zero-based index from 0 through len. At len, adds to the end.
        Insert => insert "(array: &mut Array<T>, index: Int, value: T)";
        /// Takes the element at this zero-based index and shifts later elements down.
        Remove => remove "(array: &mut Array<T>, index: Int) -> T";
        /// An independent array. Its elements must be copyable.
        Copy => copy "(array: &Array<T>) -> Array<T>";
        /// Whether an element equals value. Requires elements that `==` compares.
        Contains => contains "(array: &Array<T>, value: T) -> Bool";
        /// The first index where the element equals value, or None. Uses `==`.
        Find => find "(array: &Array<T>, value: T) -> Option<Int>";
        /// Adds Int or Float elements from the left. An empty array gives zero.
        Sum => sum "(array: &Array<T>) -> T";
        /// The smallest Int, Float or String, or None if empty.
        Min => min "(array: &Array<T>) -> Option<T>";
        /// The largest Int, Float or String, or None if empty.
        Max => max "(array: &Array<T>) -> Option<T>";
        /// Reverses the elements in place.
        Reverse => reverse "(array: &mut Array<T>)";
        /// Orders Int, Float or String elements in place. Pass `descending: true` for largest first.
        Sort => sort "(array: &mut Array<T>, descending: Bool = false)";
        /// Orders structs by an Int, Float or String field, as in `by: .person.age`.
        /// Equal values keep their order in both directions.
        SortBy => sortBy "(array: &mut Array<T>, by: .field, descending: Bool = false)";
    }
    Map {
        /// The number of entries. Keys are Int or String.
        Len => len "(map: &Map<K, V>) -> Int";
        /// Whether the key is present.
        Has => has "(map: &Map<K, V>, key: K) -> Bool";
        /// A copy of the value, or None. Requires copyable values.
        Get => get "(map: &Map<K, V>, key: K) -> Option<V>";
        /// A copy of the value or the fallback. Always evaluates the fallback.
        GetOr => getOr "(map: &Map<K, V>, key: K, fallback: V) -> V";
        /// Takes the value out of the map, or gives None if absent.
        Remove => remove "(map: &mut Map<K, V>, key: K) -> Option<V>";
        /// A new array of keys in the order a loop visits them.
        Keys => keys "(map: &Map<K, V>) -> Array<K>";
        /// Changes iteration order. Sorting by value requires Int, Float or String values.
        /// Equal values keep their order. New keys still go last.
        SortBy => sortBy "(map: &mut Map<K, V>, by: .key | .value, descending: Bool = false)";
    }
    String {
        internal Encode;
        /// The number of UTF-8 bytes.
        Len => len "(text: String) -> Int";
        /// One UTF-8 byte at a zero-based index, from 0 to 255.
        ByteAt => byteAt "(text: String, index: Int) -> Int";
        /// Bytes from start up to but excluding end. Both must be character boundaries.
        Slice => slice "(text: String, start: Int, end: Int) -> String";
        /// Puts the separator between successive parts. No parts gives an empty string.
        Join => join "(parts: &Array<String>, separator: String) -> String";
        /// The integer in decimal.
        FromInt => fromInt "(value: Int) -> String";
        /// The number as `print` shows it.
        FromFloat => fromFloat "(value: Float) -> String";
        /// Rounds to this many digits after the decimal point, from 0 to 100.
        Fixed => fixed "(value: Float, digits: Int) -> String";
        /// One character, or None if the number is not a Unicode scalar value.
        FromCodePoint => fromCodePoint "(value: Int) -> Option<String>";
    }
    Float {
        /// The same number, exactly.
        FromInt => fromInt "(value: Int) -> Float";
        /// Nearest integer. A half rounds away from zero.
        Round => round "(value: Float) -> Int";
        /// Rounds down to an integer.
        Floor => floor "(value: Float) -> Int";
        /// Rounds up to an integer.
        Ceil => ceil "(value: Float) -> Int";
        /// Square root. A negative argument panics.
        Sqrt => sqrt "(value: Float) -> Float";
    }
}
