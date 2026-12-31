//! Experiment for #149. Each slot holds one entry id. Its high bit says
//! further entries may be in the AVL tree. Only entries in that tree have
//! a nonzero height. Doubling the slot count splits buckets without moving
//! an entry or comparing any keys. Tree entries stay there until removed.
use super::{Emitter, c_type, managed};
use crate::ir::{MapOp, MapTypes, Offset, PANIC_KEY, PANIC_MEMORY, Place, Ty};
use std::fmt::Write;

pub(super) fn helpers(c: &mut String, name: &str, types: &MapTypes, heap: bool, counted: bool) {
    let key = c_type(&types.key);
    let item = c_type(&types.value);
    let hash = match types.key {
        Ty::Int => "uint32_t h = (uint32_t)key;",
        Ty::String => {
            "uint32_t h = key.len;
    for (uint32_t i = 0; i < key.len; ++i) h = (h ^ (unsigned char)key.ptr[i]) * 16777619u;
    h ^= h >> 16;"
        }
        _ => unreachable!(),
    };
    let compare = match types.key {
        Ty::Int => "(key > other) - (key < other)",
        Ty::String => {
            "key.len != other.len ? (key.len > other.len ? 1 : -1) :
            key.len ? __builtin_memcmp(key.ptr, other.ptr, key.len) : 0"
        }
        _ => unreachable!("checked map key"),
    };
    let drop_key = |target: &str| {
        if managed(&types.key, counted) {
            format!("drop_{key}(&{target});")
        } else {
            String::new()
        }
    };
    let drop_value = |target: &str| {
        if managed(&types.value, counted) {
            format!("drop_{item}(&{target});")
        } else {
            String::new()
        }
    };
    let _ = writeln!(
        c,
        r#"typedef sugu_map {name};
typedef struct {{ sugu_links links; {key} key; {item} value; }} entry_{name};
static inline entry_{name} *entries_{name}(const {name} *m) {{ return m->data; }}
static inline uint32_t mask_{name}(int32_t cap) {{
    return cap == INT32_MAX ? INT32_MAX : (uint32_t)cap * 2 - 1;
}}
static inline uint32_t *slot_{name}(const {name} *m, {key} key) {{
    {hash}
    uint32_t *slots = (uint32_t *)(entries_{name}(m) + m->cap);
    return &slots[h & mask_{name}(m->cap)];
}}
static inline int32_t find_{name}(const {name} *m, {key} key, int32_t *parent, int *side) {{
    if (!m->len) return 0;
    uint32_t hit = *slot_{name}(m, key);
    int32_t direct = hit & INT32_MAX;
    if (direct) {{
        {key} other = entries_{name}(m)[direct - 1].key;
        if (!({compare})) return direct;
    }}
    if (!(hit >> 31) && !(parent && direct)) return 0;
    int32_t id = m->root;
    while (id) {{
        const entry_{name} *entry = &entries_{name}(m)[id - 1];
        {key} other = entry->key;
        int cmp = {compare};
        if (!cmp) break;
        if (parent) {{ *parent = id; *side = cmp > 0; }}
        id = entry->links.child[cmp > 0];
    }}
    return id;
}}
static inline int32_t index_{name}(const {name} *m, {key} key, int line, int col) {{
    int32_t id = find_{name}(m, key, NULL, NULL);
    if (!id) sugu_panic("{PANIC_KEY}", line, col);
    return id - 1;
}}
static inline sugu_option_{item} remove_{name}({name} *m, {key} key) {{
    int32_t id = find_{name}(m, key, NULL, NULL);
    if (!id) return (sugu_option_{item}){{ .tag = true }};
    entry_{name} *entry = &entries_{name}(m)[id - 1];
    if (!entry->links.height) *slot_{name}(m, key) &= ~INT32_MAX;
    {}
    sugu_unlink(m, sizeof *entry, id);
    return (sugu_option_{item}){{ .f0 = entry->value }};
}}"#,
        drop_key("entry->key")
    );
    if !types.value.move_only() {
        let retain = if managed(&types.value, counted) {
            format!("(void)retain_{item}(&entry->value);")
        } else {
            String::new()
        };
        let _ = writeln!(
            c,
            r#"static inline sugu_option_{item} get_{name}(const {name} *m, {key} key) {{
    int32_t id = find_{name}(m, key, NULL, NULL);
    if (!id) return (sugu_option_{item}){{ .tag = true }};
    const entry_{name} *entry = &entries_{name}(m)[id - 1];
    {retain}
    return (sugu_option_{item}){{ .f0 = entry->value }};
}}
static inline {item} get_or_{name}(const {name} *m, {key} key, {item} fallback) {{
    int32_t id = find_{name}(m, key, NULL, NULL);
    if (!id) return fallback;
    const entry_{name} *entry = &entries_{name}(m)[id - 1];
    {retain}
    {}
    return entry->value;
}}"#,
            drop_value("fallback")
        );
    }
    if !heap {
        return;
    }
    let _ = writeln!(
        c,
        r#"static inline void insert_{name}({name} *m, {key} key, {item} value, int line, int col) {{
    int32_t parent = 0;
    int side = 0;
    int32_t id = find_{name}(m, key, &parent, &side);
    if (id) {{
        entry_{name} *entry = &entries_{name}(m)[id - 1];
        {}
        {}
        entry->value = value;
        return;
    }}
    if (m->len == m->cap) {{
        int32_t cap = m->cap == 0 ? 1 : m->cap > INT32_MAX / 2 ? INT32_MAX : m->cap * 2;
        size_t bytes;
        if (cap <= m->cap || __builtin_mul_overflow((size_t)cap, sizeof(entry_{name}), &bytes))
            sugu_panic("{PANIC_MEMORY}", line, col);
        size_t extra = ((size_t)mask_{name}(cap) + 1) * sizeof(uint32_t);
        if (extra > SIZE_MAX - bytes) sugu_panic("{PANIC_MEMORY}", line, col);
        void *data = realloc(m->data, bytes + extra);
        if (!data) sugu_panic("{PANIC_MEMORY}", line, col);
        m->data = data;
        m->cap = cap;
        __builtin_memset((char *)data + bytes, 0, extra);
        for (int32_t i = 0; i < m->len; ++i) {{
            const entry_{name} *e = &entries_{name}(m)[i];
            *slot_{name}(m, e->key) |= e->links.height ? 1u << 31 : (uint32_t)i + 1;
        }}
    }}
    id = m->spare ? m->spare : m->len + 1;
    entry_{name} *entry = &entries_{name}(m)[id - 1];
    if (m->spare) m->spare = entry->links.later;
    entry->links = (sugu_links){{ .height = 1, .earlier = m->last }};
    entry->key = key;
    entry->value = value;
    if (m->last) entries_{name}(m)[m->last - 1].links.later = id;
    else m->first = id;
    m->last = id;
    ++m->len;
    uint32_t *slot = slot_{name}(m, key);
    if (!(*slot & INT32_MAX)) {{
        *slot |= id;
        entry->links.height = 0;
        return;
    }}
    *slot |= 1u << 31;
    sugu_link(m, sizeof *entry, parent, side, id);
    sugu_balance(m, sizeof *entry, parent);
}}
static inline void drop_{name}({name} *m) {{"#,
        drop_key("key"),
        drop_value("entry->value")
    );
    if managed(&types.key, counted) || managed(&types.value, counted) {
        let _ = writeln!(
            c,
            r#"    for (int32_t id = m->first; id;) {{
        entry_{name} *entry = &entries_{name}(m)[id - 1];
        {}
        {}
        id = entry->links.later;
    }}"#,
            drop_key("entry->key"),
            drop_value("entry->value")
        );
    }
    let _ = writeln!(c, "    free(m->data);\n    *m = ({name}){{0}};\n}}");
}

impl Emitter<'_> {
    pub(super) fn map_op(&self, place: &Place, op: MapOp, span: Offset) -> String {
        let (map, ty) = self.project(place);
        let name = c_type(&ty);
        let Ty::Map(types) = &ty else { unreachable!() };
        let val = |op| self.operand(op);
        match op {
            MapOp::Has(key) => format!("(find_{name}(&{map}, {}, NULL, NULL) != 0)", val(key)),
            MapOp::Index(key) => {
                let at = span.at(self.function.origin);
                format!(
                    "index_{name}(&{map}, {}, {}, {})",
                    val(key),
                    at.line,
                    at.col
                )
            }
            MapOp::Get(key) => format!("get_{name}(&{map}, {})", val(key)),
            MapOp::GetOr(key, fallback) => format!(
                "get_or_{name}(&{map}, {}, {})",
                val(key),
                self.owned(fallback)
            ),
            MapOp::Remove(key) => format!("remove_{name}(&{map}, {})", val(key)),
            MapOp::First => format!("({map}.first - 1)"),
            MapOp::Next(slot) => format!("(entries_{name}(&{map})[{}].links.later - 1)", val(slot)),
            MapOp::Key(slot) => self.retain(
                format!("entries_{name}(&{map})[{}].key", val(slot)),
                &types.key,
            ),
        }
    }
}
