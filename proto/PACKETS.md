
# Packet Layout


| Packet ID | Name     | Intent                                  | Response                                                        | Directions  |
|-----------|----------|-----------------------------------------|-----------------------------------------------------------------|-------------|
| 0x01      | Chunk    | Upload Chunk information                | S->Runtime Upload Key, Upload ID, Byte Data C->FAIL/OK (0x04)   | C->S        |
| 0x02      | Delete   | Deletes a specific file                 | S->Upload ID, C->FAIL/OK (0x04)                                 | C->S        |
| 0x03      | List     | Information regarding all file(s)       | S->Empty->FAIL/OK (0x04), C-> Vector of Metadata (0x03)         | C->S & S->C |
| 0x04      | Message  | Bidirectional FAIL/OK message           | S->FAIL/OK Enum, Message                                        | S->C        |
| 0x05      | Request  | Asks for permission to upload a file    | S->File name, Hash, Chunks Hashes, and Size, C->RESPONSE (0x06) | S->C        |
| 0x06      | Response | Provides the Runtime Key with Upload ID | S->Runtime Upload Key, & Upload ID                              | C->S        |