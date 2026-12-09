#[derive(Debug, Clone)]
pub struct SparseSet<T> {
    dense: Vec<T>,
    dense_to_sparse: Vec<u64>,
    sparse: Vec<Option<usize>>,
    len: usize,
}

impl<T> SparseSet<T> {
    pub fn new() -> Self {
        Self {
            dense: Vec::new(),
            dense_to_sparse: Vec::new(),
            sparse: Vec::new(),
            len: 0,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            dense: Vec::with_capacity(capacity),
            dense_to_sparse: Vec::with_capacity(capacity),
            sparse: Vec::new(),
            len: 0,
        }
    }

    fn index_to_key(index: generational_arena::Index) -> (u64, u64) {
        let val = index.into_raw_parts();
        (val.0 as u64, val.1 as u64)
    }

    fn key_to_sparse_idx(index: generational_arena::Index) -> usize {
        let (idx, _) = Self::index_to_key(index);
        idx as usize
    }

    pub fn insert(&mut self, index: generational_arena::Index, value: T) {
        let sparse_idx = Self::key_to_sparse_idx(index);

        if sparse_idx >= self.sparse.len() {
            self.sparse.resize(sparse_idx + 1, None);
        }

        if let Some(dense_idx) = self.sparse[sparse_idx] {
            if dense_idx < self.dense.len() {
                self.dense[dense_idx] = value;
                return;
            }
        }

        let dense_idx = self.dense.len();
        self.dense.push(value);
        self.dense_to_sparse.push(sparse_idx as u64);
        self.sparse[sparse_idx] = Some(dense_idx);
        self.len += 1;
    }

    pub fn get(&self, index: generational_arena::Index) -> Option<&T> {
        let sparse_idx = Self::key_to_sparse_idx(index);
        if sparse_idx >= self.sparse.len() {
            return None;
        }
        self.sparse[sparse_idx].map(|dense_idx| &self.dense[dense_idx])
    }

    pub fn get_mut(&mut self, index: generational_arena::Index) -> Option<&mut T> {
        let sparse_idx = Self::key_to_sparse_idx(index);
        if sparse_idx >= self.sparse.len() {
            return None;
        }
        self.sparse[sparse_idx].map(move |dense_idx| &mut self.dense[dense_idx])
    }

    pub fn remove(&mut self, index: generational_arena::Index) -> Option<T> {
        let sparse_idx = Self::key_to_sparse_idx(index);
        if sparse_idx >= self.sparse.len() {
            return None;
        }

        if let Some(dense_idx) = self.sparse[sparse_idx].take() {
            if dense_idx < self.dense.len() {
                let last_dense = self.dense.len() - 1;
                let value;
                if dense_idx != last_dense {
                    let last_sparse = self.dense_to_sparse[last_dense] as usize;
                    self.sparse[last_sparse] = Some(dense_idx);
                    self.dense_to_sparse[dense_idx] = last_sparse as u64;
                    value = self.dense.swap_remove(dense_idx);
                    self.dense_to_sparse.swap_remove(dense_idx);
                } else {
                    self.dense_to_sparse.pop();
                    value = self.dense.pop()?;
                }
                self.len -= 1;
                return Some(value);
            }
        }
        None
    }

    pub fn contains(&self, index: generational_arena::Index) -> bool {
        let sparse_idx = Self::key_to_sparse_idx(index);
        if sparse_idx >= self.sparse.len() {
            return false;
        }
        self.sparse[sparse_idx].is_some()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.dense.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.dense.iter_mut()
    }
}

impl<T> Default for SparseSet<T> {
    fn default() -> Self {
        Self::new()
    }
}
