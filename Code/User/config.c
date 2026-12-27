#include "config.h"

config_t g_config;
uint32_t uid[3];

/* 擦除 Flash 页面 */
void Flash_ErasePage(void) {
    FLASH_EraseInitTypeDef eraseInitStruct;
    uint32_t pageError = 0;

    eraseInitStruct.TypeErase = FLASH_TYPEERASE_PAGES;
    eraseInitStruct.PageAddress = FLASH_USER_START_ADDR;
    eraseInitStruct.NbPages = 1;

    HAL_FLASH_Unlock();
    if (HAL_FLASHEx_Erase(&eraseInitStruct, &pageError) != HAL_OK) {
        Error_Handler();
    }
    HAL_FLASH_Lock();
}

/* 写入配置数据到 Flash */
void Flash_WriteConfig(config_t* p_config) {
    HAL_FLASH_Unlock();

    /* 写入连续的配置项到 Flash（32 位对齐） */
    HAL_FLASH_Program(FLASH_TYPEPROGRAM_WORD, FLASH_USER_START_ADDR,     p_config->i2c_addr);
    HAL_FLASH_Program(FLASH_TYPEPROGRAM_WORD, FLASH_USER_START_ADDR + 4, p_config->config2);
    HAL_FLASH_Program(FLASH_TYPEPROGRAM_WORD, FLASH_USER_START_ADDR + 8, p_config->config3);

    HAL_FLASH_Lock();
}

/* 读取配置数据 */
void Flash_ReadConfig(config_t* p_config) {
    p_config->i2c_addr = (*(__IO uint32_t*)FLASH_USER_START_ADDR) & 0xff;
    p_config->config2 = *(__IO uint32_t*)(FLASH_USER_START_ADDR + 4);
    p_config->config3 = *(__IO uint32_t*)(FLASH_USER_START_ADDR + 8);
}

void Config_Read_ChipID(void)
{
    uid[0] = *(__IO uint32_t *)(UID_BASE + 0);
    uid[1] = *(__IO uint32_t *)(UID_BASE + 4);
    uid[2] = *(__IO uint32_t *)(UID_BASE + 8);
}

void Config_Read(void)
{
    Flash_ReadConfig(&g_config);
}

void Config_Write(void)
{
    Flash_ErasePage();
    Flash_WriteConfig(&g_config);

    config_t readConfig;
    Flash_ReadConfig(&readConfig);

    /* 检查读取的数据是否正确 */
    if (readConfig.i2c_addr == g_config.i2c_addr &&
        readConfig.config2 == g_config.config2 &&
        readConfig.config3 == g_config.config3) {

    } else {
        Error_Handler();
    }
}
