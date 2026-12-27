#include "func.h"

uint16_t adc_arr[4];

func_hardware_t func_chx[8] = {
    [FUNC_CH1] = {
        .port = CH1_TIM14CH1_ADC4_GPIO_Port,
        .io_cfg = {
            .Pin = CH1_TIM14CH1_ADC4_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .io_cfg_custom = {
            .Pin = CH1_TIM14CH1_ADC4_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .htim = &htim14,
        .tim_chx = TIM_CHANNEL_1,
        .tim_freq = 1000, /* must have a default value */
        .tim_duty = 50,   /* must have a default value too */
        .pwm_cfg = {
            .Pin = CH1_TIM14CH1_ADC4_Pin,
            .Mode = GPIO_MODE_AF_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_HIGH,
            .Alternate = GPIO_AF4_TIM14,
        },

        .hadc = &hadc,
        .adc_chx = ADC_CHANNEL_4,
        .adc_cfg = {
            .Pin = CH1_TIM14CH1_ADC4_Pin,
            .Mode = GPIO_MODE_ANALOG,
            .Pull = GPIO_NOPULL,
            .Speed = GPIO_SPEED_FREQ_HIGH,
        },
    },
    [FUNC_CH2] = {
        .port = CH2_TIM16CH1_ADC6_GPIO_Port,
        .io_cfg = {
            .Pin = CH2_TIM16CH1_ADC6_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .io_cfg_custom = {
            .Pin = CH2_TIM16CH1_ADC6_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .htim = &htim16,
        .tim_chx = TIM_CHANNEL_1,
        .tim_freq = 1000, /* must have a default value */
        .tim_duty = 50,   /* must have a default value too */
        .pwm_cfg = {
            .Pin = CH2_TIM16CH1_ADC6_Pin,
            .Mode = GPIO_MODE_AF_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_HIGH,
            .Alternate = GPIO_AF5_TIM16,
        },

        .hadc = &hadc,
        .adc_chx = ADC_CHANNEL_6,
        .adc_cfg = {
            .Pin = CH2_TIM16CH1_ADC6_Pin,
            .Mode = GPIO_MODE_ANALOG,
            .Pull = GPIO_NOPULL,
            .Speed = GPIO_SPEED_FREQ_HIGH,
        },
    },
    [FUNC_CH3] = {
        .port = CH3_TIM17CH1_ADC7_GPIO_Port,
        .io_cfg = {
            .Pin = CH3_TIM17CH1_ADC7_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .io_cfg_custom = {
            .Pin = CH3_TIM17CH1_ADC7_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .htim = &htim17,
        .tim_chx = TIM_CHANNEL_1,
        .tim_freq = 1000, /* must have a default value */
        .tim_duty = 50,   /* must have a default value too */
        .pwm_cfg = {
            .Pin = CH3_TIM17CH1_ADC7_Pin,
            .Mode = GPIO_MODE_AF_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_HIGH,
            .Alternate = GPIO_AF5_TIM17,
        },

        .hadc = &hadc,
        .adc_chx = ADC_CHANNEL_7,
        .adc_cfg = {
            .Pin = CH3_TIM17CH1_ADC7_Pin,
            .Mode = GPIO_MODE_ANALOG,
            .Pull = GPIO_NOPULL,
            .Speed = GPIO_SPEED_FREQ_HIGH,
        },
    },
    [FUNC_CH4] = {
        .port = CH4_TIM3CH4_ADC9_GPIO_Port,
        .io_cfg = {
            .Pin = CH4_TIM3CH4_ADC9_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .io_cfg_custom = {
            .Pin = CH4_TIM3CH4_ADC9_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .htim = &htim3,
        .tim_chx = TIM_CHANNEL_4,
        .tim_freq = 1000, /* must have a default value */
        .tim_duty = 50,   /* must have a default value too */
        .pwm_cfg = {
            .Pin = CH4_TIM3CH4_ADC9_Pin,
            .Mode = GPIO_MODE_AF_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_HIGH,
            .Alternate = GPIO_AF1_TIM3,
        },

        .hadc = &hadc,
        .adc_chx = ADC_CHANNEL_9,
        .adc_cfg = {
            .Pin = CH4_TIM3CH4_ADC9_Pin,
            .Mode = GPIO_MODE_ANALOG,
            .Pull = GPIO_NOPULL,
            .Speed = GPIO_SPEED_FREQ_HIGH,
        },
    },
    [FUNC_CH5_GPIO] = {
        .port = IO_0_GPIO_Port,
        .io_cfg = {
            .Pin = IO_0_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        /* io_cfg_custom 缺省会零初始化（Pin=0），Func_IO_Config 将空操作 → 方向设置失效 */
        .io_cfg_custom = {
            .Pin = IO_0_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
    },
    [FUNC_CH6_GPIO] = {
        .port = IO_1_GPIO_Port,
        .io_cfg = {
            .Pin = IO_1_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .io_cfg_custom = {
            .Pin = IO_1_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
    },
    [FUNC_CH7_GPIO] = {
        .port = IO_2_GPIO_Port,
        .io_cfg = {
            .Pin = IO_2_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .io_cfg_custom = {
            .Pin = IO_2_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
    },
    [FUNC_CH8_GPIO] = {
        .port = IO_3_GPIO_Port,
        .io_cfg = {
            .Pin = IO_3_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
        .io_cfg_custom = {
            .Pin = IO_3_Pin,
            .Mode = GPIO_MODE_OUTPUT_PP,
            .Pull = GPIO_PULLUP,
            .Speed = GPIO_SPEED_FREQ_MEDIUM,
        },
    },
};

#define ASSERT_CHX(chx) if (chx > FUNC_CH8_GPIO) { return FUNC_STATE_ERR; }
#define ASSERT_CHX_FUNC(chx, func) if (func_chx[chx].func == NULL) { return FUNC_STATE_ERR; }

func_state_t Func_CHx_Config(func_ch_t chx, func_mode_t mode)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, port);
    func_hardware_t *p_chx = &func_chx[chx];
    switch (mode)
    {
    case FUNC_MODE_IO:
        HAL_GPIO_DeInit(p_chx->port, p_chx->io_cfg.Pin);
        if (p_chx->htim != NULL)
        {
            HAL_TIM_PWM_Stop(p_chx->htim, p_chx->tim_chx);
        }
        HAL_GPIO_Init(p_chx->port, &p_chx->io_cfg);
        break;
    case FUNC_MODE_PWM:
        HAL_GPIO_DeInit(p_chx->port, p_chx->io_cfg.Pin);
        if (p_chx->htim != NULL)
        {
            HAL_TIM_PWM_Stop(p_chx->htim, p_chx->tim_chx);
        }
        HAL_GPIO_Init(p_chx->port, &p_chx->pwm_cfg);
        break;
    case FUNC_MODE_ADC:
        HAL_GPIO_DeInit(p_chx->port, p_chx->io_cfg.Pin);
        if (p_chx->htim != NULL)
        {
            HAL_TIM_PWM_Stop(p_chx->htim, p_chx->tim_chx);
        }
        HAL_GPIO_Init(p_chx->port, &p_chx->adc_cfg);
        break;

    default:
        break;
    }
    return FUNC_STATE_OK;
}

func_state_t Func_IO_Config(func_ch_t chx, uint8_t inout, uint8_t pull)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, port);
    func_hardware_t *p_chx = &func_chx[chx];
    p_chx->io_cfg_custom.Pull = (1 == pull) ? GPIO_PULLUP : GPIO_PULLDOWN;
    p_chx->io_cfg_custom.Mode = (1 == inout) ? GPIO_MODE_OUTPUT_PP : GPIO_MODE_INPUT;
    HAL_GPIO_Init(p_chx->port, &p_chx->io_cfg_custom);
    return FUNC_STATE_OK;
}

func_state_t Func_IO_SetOut(func_ch_t chx, uint8_t out)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, port);
    func_hardware_t *p_chx = &func_chx[chx];
    HAL_GPIO_WritePin(p_chx->port, p_chx->io_cfg.Pin, (GPIO_PinState)out);
    return FUNC_STATE_OK;
}

func_state_t Func_IO_GetIn(func_ch_t chx, uint8_t* in)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, port);
    func_hardware_t *p_chx = &func_chx[chx];
    *in = HAL_GPIO_ReadPin(p_chx->port, p_chx->io_cfg.Pin);
    return FUNC_STATE_OK;
}

func_state_t Func_IO_Toggle(func_ch_t chx)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, port);
    func_hardware_t *p_chx = &func_chx[chx];
    HAL_GPIO_TogglePin(p_chx->port, p_chx->io_cfg.Pin);
    return FUNC_STATE_OK;
}

/* 10Hz ~ 480000Hz */
uint32_t get_sub(uint32_t freq)
{
    if (freq == 0) return 0xffffffff;
    return (48000000 / freq / 100 - 1);
}

func_state_t Func_PWM_Set_Duty(func_ch_t chx, uint32_t duty)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, htim);
    func_hardware_t *p_chx = &func_chx[chx];
    p_chx->tim_duty = duty;
    return FUNC_STATE_OK;
}

func_state_t Func_PWM_Set_Freq(func_ch_t chx, uint32_t freq)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, htim);
    func_hardware_t *p_chx = &func_chx[chx];
    p_chx->tim_freq = freq;
    return FUNC_STATE_OK;
}

func_state_t Func_PWM_Set_Enable(func_ch_t chx, uint32_t is_enable)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, htim);
    func_hardware_t *p_chx = &func_chx[chx];
    if (1 == is_enable)
    {
        __HAL_TIM_PRESCALER(p_chx->htim, get_sub(p_chx->tim_freq));
        __HAL_TIM_SetCompare(p_chx->htim, p_chx->tim_chx, p_chx->tim_duty);
        HAL_TIM_PWM_Start(p_chx->htim, p_chx->tim_chx);
    } else
    {
        HAL_TIM_PWM_Stop(p_chx->htim, p_chx->tim_chx);
    }
    return FUNC_STATE_OK;
}

func_state_t Func_ADC_Get_Val(func_ch_t chx, uint16_t *value)
{
    ASSERT_CHX(chx);
    ASSERT_CHX_FUNC(chx, hadc);
    *value = adc_arr[chx];
    return FUNC_STATE_OK;
}

func_state_t Func_ADC_Start_All(void)
{
    HAL_ADC_Start_DMA(&hadc, (uint32_t *)adc_arr, 4);
    return FUNC_STATE_OK;
}

func_state_t Func_ADC_Stop_All(void)
{
    HAL_ADC_Stop_DMA(&hadc);
    return FUNC_STATE_OK;
}
