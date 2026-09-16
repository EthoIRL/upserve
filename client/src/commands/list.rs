use crate::commands::command::{Command, CommandError};
use crate::data::config::ClientConfig;
use chrono::{Local, TimeZone};
use clap_derive::Args;
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL_CONDENSED;
use comfy_table::{Attribute, Cell, Color, ContentArrangement, Table};
use human_bytes::human_bytes;
use proto::data::state::{Connection, State};
use proto::network::r#impl::list::ListPacket;
use proto::network::packet::PacketInfo;
use std::sync::Arc;
use tracing::{error, info};

#[derive(Debug, Args)]
pub struct ListCommand;

impl Command for ListCommand {
    fn handle(
        &self,
        connection: &mut Connection,
        state: &Arc<State<ClientConfig>>,
    ) -> Result<(), CommandError> {
        if let Err(err) = connection.send_packet(state, ListPacket::new(vec![])) {
            error!(
                "Failed to send deletion request, catastrophic error! ({})",
                err
            );
        }

        state.generic_connection(connection, |_, id, data| {
            match id {
                ListPacket::ID => {
                    let Ok(list) = bitcode::decode::<ListPacket>(&data) else {
                        error!("Failed to decode list response packet");
                        return false;
                    };

                    if list.content.is_empty() {
                        info!("Couldn't find any uploads!");
                        return false;
                    }

                    let mut table = Table::new();

                    let mut table_headers = vec![
                        Cell::new("ID")
                            .fg(Color::Cyan)
                            .add_attribute(Attribute::Bold),
                        Cell::new("Name").add_attribute(Attribute::Bold),
                        Cell::new("Size").add_attribute(Attribute::Bold),
                        Cell::new("Type").add_attribute(Attribute::Bold),
                        Cell::new("Creation (local)").add_attribute(Attribute::Bold),
                    ];

                    if !state.config.domains.is_empty() {
                        table_headers.push(Cell::new("Sites").add_attribute(Attribute::Bold))
                    }
                    
                    table
                        .load_preset(UTF8_FULL_CONDENSED)
                        .apply_modifier(UTF8_ROUND_CORNERS)
                        .set_content_arrangement(ContentArrangement::Dynamic)
                        .set_header(table_headers);

                    let total_size = list.content.iter().map(|m| m.size as f64).sum::<f64>();

                    for content in &list.content {
                        let ts = Local.timestamp_millis_opt(content.upload_date).unwrap();

                        let mut row = vec![
                            Cell::new(&content.id).fg(Color::Cyan),
                            Cell::new(content.name.clone()),
                            Cell::new(human_bytes(content.size as f64)).fg(Color::Green),
                            Cell::new(&content.mime),
                            Cell::new(ts.format("%F %R").to_string()),
                        ];

                        if !state.config.domains.is_empty() {
                            let domains = state.config.domains
                                .iter()
                                .map(|domain| format!("{}/{}", domain, content.id))
                                .collect::<Vec<String>>()
                                .join(", ");
                            
                            row.push(Cell::new(domains));
                        }

                        table.add_row(row);
                    }

                    table.add_row(vec![
                        Cell::new(format!("{} file(s)", list.content.len()))
                            .fg(Color::Yellow)
                            .add_attribute(Attribute::Bold),
                        Cell::new(""),
                        Cell::new(human_bytes(total_size)).add_attribute(Attribute::Bold),
                        Cell::new(""),
                        Cell::new(""),
                    ]);

                    println!("{table}");
                }
                _ => error!("List parser cannot handle unknown packet! (ID: {})", id),
            }
            false
        });

        Ok(())
    }
}
