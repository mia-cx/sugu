/* Each map keeps its entries in one buffer. A link is a one-based index so
   the zero value is an empty map. Reallocation and rotations preserve slots. */
typedef struct {
    void *data;
    int32_t len, cap, root, first, last, spare;
} sugu_map;

/* First member of every entry, followed by its typed key and value. */
typedef struct {
    int32_t child[2], parent, height, earlier, later;
} sugu_links;

static inline sugu_links *sugu_node(const sugu_map *m, size_t stride, int32_t id) {
    return (sugu_links *)((char *)m->data + (id - 1) * stride);
}

static inline int32_t sugu_height(const sugu_map *m, size_t stride, int32_t id) {
    return id ? sugu_node(m, stride, id)->height : 0;
}

static inline int sugu_measure(sugu_map *m, size_t stride, int32_t id) {
    sugu_links *node = sugu_node(m, stride, id);
    int left = sugu_height(m, stride, node->child[0]);
    int right = sugu_height(m, stride, node->child[1]);
    node->height = 1 + (left > right ? left : right);
    return right - left;
}

static inline void sugu_link(sugu_map *m, size_t stride, int32_t parent, int side, int32_t id) {
    if (parent) sugu_node(m, stride, parent)->child[side] = id;
    else m->root = id;
    if (id) sugu_node(m, stride, id)->parent = parent;
}

static inline void sugu_substitute(sugu_map *m, size_t stride, int32_t old, int32_t id) {
    int32_t parent = sugu_node(m, stride, old)->parent;
    int side = parent && sugu_node(m, stride, parent)->child[1] == old;
    sugu_link(m, stride, parent, side, id);
}

static inline int32_t sugu_rotate(sugu_map *m, size_t stride, int32_t id, int side) {
    int32_t up = sugu_node(m, stride, id)->child[side];
    sugu_substitute(m, stride, id, up);
    sugu_link(m, stride, id, side, sugu_node(m, stride, up)->child[!side]);
    sugu_link(m, stride, up, !side, id);
    sugu_measure(m, stride, id);
    sugu_measure(m, stride, up);
    return up;
}

/* Restore the AVL height bound from the changed branch to the root. */
static inline void sugu_balance(sugu_map *m, size_t stride, int32_t id) {
    while (id) {
        int diff = sugu_measure(m, stride, id);
        if (diff < -1 || diff > 1) {
            int side = diff > 0;
            int32_t high = sugu_node(m, stride, id)->child[side];
            sugu_links *node = sugu_node(m, stride, high);
            if (sugu_height(m, stride, node->child[!side]) > sugu_height(m, stride, node->child[side]))
                sugu_rotate(m, stride, high, !side);
            id = sugu_rotate(m, stride, id, side);
        }
        id = sugu_node(m, stride, id)->parent;
    }
}

static inline void sugu_unlink(sugu_map *m, size_t stride, int32_t id) {
    sugu_links *node = sugu_node(m, stride, id);
    if (node->height) {
        int32_t left = node->child[0], right = node->child[1], parent = node->parent;
        if (!left || !right) {
            sugu_substitute(m, stride, id, left ? left : right);
        } else {
            /* Move the successor's links. The entry stays in insertion order. */
            int32_t up = right;
            while (sugu_node(m, stride, up)->child[0]) up = sugu_node(m, stride, up)->child[0];
            parent = sugu_node(m, stride, up)->parent;
            if (parent == id) {
                parent = up;
            } else {
                sugu_substitute(m, stride, up, sugu_node(m, stride, up)->child[1]);
                sugu_link(m, stride, up, 1, right);
            }
            sugu_substitute(m, stride, id, up);
            sugu_link(m, stride, up, 0, left);
        }
        sugu_balance(m, stride, parent);
    }
    if (node->earlier) sugu_node(m, stride, node->earlier)->later = node->later;
    else m->first = node->later;
    if (node->later) sugu_node(m, stride, node->later)->earlier = node->earlier;
    else m->last = node->earlier;
    node->later = m->spare;
    m->spare = id;
    --m->len;
}
