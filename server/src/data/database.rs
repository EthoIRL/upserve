use fjall::{Database, Keyspace};
use proto::packets::generic::generic::Content;

pub struct UpserveDatabase {
    database: Database,

    content_metadata: Keyspace,
    content_data: Keyspace
}

impl UpserveDatabase {
    pub fn get_metadata(&self, id: &[u8; 3]) -> fjall::Result<Option<Content>> {
        let Some(item) = self.content_metadata.get(id)? else {
            return Ok(None);
        };

        let mut metadata: Content = bitcode::decode(&item).expect("w");


        // let mut song: Song = rmp_serde::from_slice(&item).expect("should deserialize");
        // metadata.clone_into(&mut metadata.id);
        //
        // Ok(Some(song))


        Err(fjall::Error::InvalidVersion(None))
    }
}