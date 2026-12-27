#ifndef _CONFIG_H
#define _CONFIG_H

#ifdef __cplusplus
extern "C"{
#endif

#include "main.h"

/* Flash 用户配置区的起始地址（最后一页） */
#define FLASH_USER_START_ADDR   ((uint32_t)0x08007C00)  // 用户配置存储的开始地址
#define FLASH_USER_END_ADDR     ((uint32_t)0x08007FFF)  // 用户配置存储的结束地址

typedef struct _config_t
{
    uint32_t i2c_addr;
    uint32_t config2;
    uint32_t config3;
} config_t;

extern uint32_t uid[3];
extern config_t g_config;

void Config_Read(void);
void Config_Read_ChipID(void);
void Config_Write(void);

#ifdef __cplusplus
}
#endif
#endif // _CONFIG_H
