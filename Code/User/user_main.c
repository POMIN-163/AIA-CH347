#include "func.h"
#include "config.h"
#include "slavei2c.h"

typedef enum _slave_cmd_t
{
    SLAVE_CMD_NULL    = 0x01,
    SLAVE_CMD_ONLINE  = 0x02,
    SLAVE_CMD_CHx_CFG = 0x03,

    SLAVE_CMD_IO_CFG  = 0x11,
    SLAVE_CMD_IO_SET  = 0x12,
    SLAVE_CMD_IO_TOG  = 0x13,
    SLAVE_CMD_IO_GET  = 0x14,

    SLAVE_CMD_PWM_CFG = 0x21,
    SLAVE_CMD_PWM_EN  = 0x22,

    SLAVE_CMD_ADC_GET = 0x31,

    SLAVE_CMD_RSTO_SET = 0x41,
    SLAVE_CMD_BOOTO_SET = 0x42,
    SLAVE_CMD_OUT_CFG   = 0x43,
    SLAVE_CMD_OUT_STATE = 0x44,

    SLAVE_CMD_ADDR_SET = 0x91,
    SLAVE_CMD_CFGMODE_SET = 0x92,
    SLAVE_CMD_RST_MCU     = 0x93,
} slave_cmd_t;

uint8_t is_config = 0;
uint8_t is_running = 0;

void Slave_cb(uint16_t addr)
{
    /* 七位地址 */
    addr >>= 1;
    if (g_config.i2c_addr == addr)
    {
        switch (i2c_buffer[0])
        {
        case SLAVE_CMD_NULL:

            break;
        case SLAVE_CMD_ONLINE:
            i2c_buffer[0] = 0;
            if (i2c_buffer[1] == 0xAA)
            {
                i2c_buffer[1] = (~i2c_buffer[1]) & 0xff;
            }
            break;
        case SLAVE_CMD_CHx_CFG:
            i2c_buffer[0] = Func_CHx_Config(i2c_buffer[1], i2c_buffer[2]);
            break;
        case SLAVE_CMD_IO_CFG:
            i2c_buffer[0] = Func_IO_Config(i2c_buffer[1], i2c_buffer[2], i2c_buffer[3]);

            break;
        case SLAVE_CMD_IO_SET:
            i2c_buffer[0] = Func_IO_SetOut(i2c_buffer[1], i2c_buffer[2]);

            break;
        case SLAVE_CMD_IO_GET:
            i2c_buffer[0] = Func_IO_GetIn(i2c_buffer[1], &i2c_buffer[2]);

            break;
        case SLAVE_CMD_IO_TOG:
            i2c_buffer[0] = Func_IO_Toggle(i2c_buffer[1]);

            break;
        case SLAVE_CMD_PWM_CFG:
            i2c_buffer[0] = Func_PWM_Set_Freq(i2c_buffer[1], (i2c_buffer[2] | i2c_buffer[3] << 8 | i2c_buffer[4] << 16 | i2c_buffer[5] << 24));
            i2c_buffer[0] |= Func_PWM_Set_Duty(i2c_buffer[1], i2c_buffer[6]);
            break;
        case SLAVE_CMD_PWM_EN:
            i2c_buffer[0] = Func_PWM_Set_Enable(i2c_buffer[1], i2c_buffer[2]);
            break;
        case SLAVE_CMD_ADC_GET:
            i2c_buffer[0] = Func_ADC_Get_Val(i2c_buffer[1], (uint16_t *) &i2c_buffer[2]);
            break;
        case SLAVE_CMD_RSTO_SET:
            HAL_GPIO_WritePin(RST_O_GPIO_Port, RST_O_Pin, i2c_buffer[1]);
            i2c_buffer[0] = 0;
            break;
        case SLAVE_CMD_BOOTO_SET:
            HAL_GPIO_WritePin(BOOT_O_GPIO_Port, BOOT_O_Pin, i2c_buffer[1]);
            i2c_buffer[0] = 0;
            break;
        /* mask: bit0=RST bit1=BOOT；cfg: bit=RST开漏 bit1=BOOT开漏（仅RAM，复位后回默认） */
        case SLAVE_CMD_OUT_CFG:
            if (i2c_buffer[1] & 0x01)
            {
                if (i2c_buffer[2] & 0x01) GPIOA->OTYPER |= GPIO_OTYPER_OT_0;
                else GPIOA->OTYPER &= ~GPIO_OTYPER_OT_0;
            }
            if (i2c_buffer[1] & 0x02)
            {
                if (i2c_buffer[2] & 0x02) GPIOA->OTYPER |= GPIO_OTYPER_OT_1;
                else GPIOA->OTYPER &= ~GPIO_OTYPER_OT_1;
            }
            i2c_buffer[0] = 0;
            break;
        /* 读回: bit0=RST ODR bit1=BOOT ODR bit2=RST IDR bit3=BOOT IDR bit4=RST开漏 bit5=BOOT开漏 */
        case SLAVE_CMD_OUT_STATE:
            i2c_buffer[1] =
                ((GPIOA->ODR & GPIO_ODR_0) ? 0x01 : 0) |
                ((GPIOA->ODR & GPIO_ODR_1) ? 0x02 : 0) |
                ((GPIOA->IDR & GPIO_IDR_0) ? 0x04 : 0) |
                ((GPIOA->IDR & GPIO_IDR_1) ? 0x08 : 0) |
                ((GPIOA->OTYPER & GPIO_OTYPER_OT_0) ? 0x10 : 0) |
                ((GPIOA->OTYPER & GPIO_OTYPER_OT_1) ? 0x20 : 0);
            i2c_buffer[0] = 0;
            break;
        case SLAVE_CMD_ADDR_SET:
            if (is_config)
            {
                g_config.i2c_addr = i2c_buffer[1];
                Config_Write();
                // HAL_Delay(100);
                // HAL_NVIC_SystemReset();

                hi2c1.Init.OwnAddress1 = g_config.i2c_addr << 1;
                HAL_I2C_Init(&hi2c1);
                i2c_buffer[0] = 0;
                is_config = 0;
            }
            else
            {
                i2c_buffer[0] = 1;
            }
            break;
        case SLAVE_CMD_CFGMODE_SET:
            if (i2c_buffer[1] == 0xAA)
            {
                is_config = 1;
                i2c_buffer[1] = (~i2c_buffer[1]) & 0xff;
            }
            else if (i2c_buffer[1] == 0xBB)
            {
                is_config = 0;
                i2c_buffer[1] = (~i2c_buffer[1]) & 0xff;
            }
            i2c_buffer[0] = 0;
            break;
        // case SLAVE_CMD_RST_MCU:
        //     HAL_Delay(100);
        //     HAL_NVIC_SystemReset();
        //     break;
        default:
            break;
        }
    }
}

void user_main(void)
{
    uint32_t tick = HAL_GetTick();
    uint32_t tick_last = HAL_GetTick();
    uint32_t tick2 = HAL_GetTick();
    uint32_t tick_last2 = HAL_GetTick();
    // 切CH442Q，禁用SWD，防止被调试器占用
    HAL_GPIO_WritePin(SW_SWD_GPIO_Port, SW_SWD_Pin, GPIO_PIN_SET);
    Config_Read_ChipID();
    Config_Read();
    if (0xff == g_config.i2c_addr)
    {
        g_config.i2c_addr = 0x6f;
        Config_Write();
    }

    Slave_Init(g_config.i2c_addr, Slave_cb);
    Func_ADC_Start_All();

    while (1)
    {
        is_running = !HAL_GPIO_ReadPin(USB_ACT_GPIO_Port, USB_ACT_Pin);

        tick = HAL_GetTick();
        if (tick - tick_last > 300)
        {
            if (is_config)
            {
                HAL_GPIO_TogglePin(LED_CFG_GPIO_Port, LED_CFG_Pin);
            }
            else
            {
                HAL_GPIO_WritePin(LED_CFG_GPIO_Port, LED_CFG_Pin, GPIO_PIN_RESET);
            }
            tick_last = tick;
        }
        tick2 = HAL_GetTick();
        if (tick2 - tick_last2 > 500)
        {
            if (is_running)
            {
                HAL_GPIO_TogglePin(LED_RUN_GPIO_Port, LED_RUN_Pin);
            }
            tick_last2 = tick2;
        }
        Slave_Process();
    }
}


