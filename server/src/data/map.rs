use std::collections::HashMap;
use bitcode::{Decode, Encode};
use crate::data::content::Content;

#[derive(Default, Encode, Decode)]
pub struct ContentMap {
    pub values: Vec<Content>,
    ids: HashMap<String, usize>,
    keys: HashMap<u32, usize>
}

impl ContentMap {
    pub fn new() -> Self {
        Self {
            values: vec![],
            ids: HashMap::new(),
            keys: HashMap::new(),
        }
    }
    
    pub fn insert(&mut self, value: Content) {
        let index = self.values.len();
        self.ids.insert(value.id.clone(), index);
        self.keys.insert(value.key, index);

        self.values.push(value);
    }
    
    pub fn get_by_id(&self, id: &str) -> Option<&Content> {
        self.values.get(*self.ids.get(id)?)
    }

    pub fn get_by_id_mut(&mut self, id: &str) -> Option<&mut Content> {
        self.values.get_mut(*self.ids.get(id)?)
    }
    
    pub fn get_by_key(&self, key: u32) -> Option<&Content> {
        self.values.get(*self.keys.get(&key)?)
    }

    pub fn get_by_key_mut(&mut self, key: u32) -> Option<&mut Content> {
        self.values.get_mut(*self.keys.get(&key)?)
    }
    
    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn remove_by_id(&mut self, id: &str) -> Option<Content> {
        let index = self.ids.get(id).copied()?;
        self.remove_at(index)
    }

    pub fn remove_by_key(&mut self, key: u32) -> Option<Content> {
        let index = self.keys.get(&key).copied()?;
        self.remove_at(index)
    }

    fn remove_at(&mut self, index: usize) -> Option<Content> {
        let removed = self.values.swap_remove(index);

        self.ids.remove(&removed.id);
        self.keys.remove(&removed.key);

        if index < self.values.len() {
            let moved = &self.values.get(index)?;

            self.ids.insert(moved.id.clone(), index);
            self.keys.insert(moved.key, index);
        }

        Some(removed)
    }

    pub fn contains_id(&self, id: &str) -> bool {
        self.ids.contains_key(id)
    }

    pub fn contains_key(&self, key: u32) -> bool {
        self.keys.contains_key(&key)
    }
}