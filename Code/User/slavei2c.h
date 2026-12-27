#ifndef _SLAVEI2C_H
#define _SLAVEI2C_H

#ifdef __cplusplus
extern "C"{
#endif

#include "main.h"

typedef void (*slave_cb) (uint16_t addr);
extern uint8_t i2c_buffer[16];

void Slave_Init(uint8_t addr, slave_cb _cb);
void Slave_Process(void);

#ifdef __cplusplus
}
#endif
#endif // _SLAVEI2C_H
