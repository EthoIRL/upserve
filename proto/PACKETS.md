
# Packet Layout


| Packet ID | Name     | Intent                      | Response                                 | Directions |
|-----------|----------|-----------------------------|------------------------------------------|------------|
| 0x01      | List     | Lists all available content | S->IDs, Names, Length, Type, Upload Date | C->S       |
| 0x02      | Upload   | Uploads a chunk of a file   | S->FAIL/OK                               | C->S       |
| 0x03      | Delete   | Deletes a specific file     | S->FAIL/OK                               | C->S       |
| 0x04      | Response |                             | S->C->?                                  | S->C       |