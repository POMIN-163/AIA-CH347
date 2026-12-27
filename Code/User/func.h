#ifndef _FUNC_H
#define _FUNC_H

#ifdef __cplusplus
extern "C"{
#endif

#include "main.h"

typedef enum _func_ch_t
{
    FUNC_CH1 = 0,
    FUNC_CH2,
    FUNC_CH3,
    FUNC_CH4,
    FUNC_CH5_GPIO,
    FUNC_CH6_GPIO,
    FUNC_CH7_GPIO,
    FUNC_CH8_GPIO,
} func_ch_t;

typedef enum _func_mode_t
{
    FUNC_MODE_NONE = 0,
    FUNC_MODE_IO,
    FUNC_MODE_PWM,
    FUNC_MODE_ADC,
} func_mode_t;

typedef enum _func_state_t
{
    FUNC_STATE_OK = 0,
    FUNC_STATE_ERR,
} func_state_t;

typedef struct _func_hardware_t
{
    /* IO */
    GPIO_TypeDef *port;
    GPIO_InitTypeDef io_cfg;
    GPIO_InitTypeDef io_cfg_custom;

    /* PWM */
    TIM_HandleTypeDef *htim;
    uint32_t tim_chx;
    uint32_t tim_freq;
    uint32_t tim_duty;
    GPIO_InitTypeDef pwm_cfg;

    /* ADC */
    ADC_HandleTypeDef *hadc;
    uint32_t adc_chx;
    GPIO_InitTypeDef adc_cfg;

} func_hardware_t;

func_state_t Func_CHx_Config(func_ch_t chx, func_mode_t mode);

func_state_t Func_IO_Config(func_ch_t chx, uint8_t inout, uint8_t pull);
func_state_t Func_IO_SetOut(func_ch_t chx, uint8_t out);
func_state_t Func_IO_GetIn(func_ch_t chx, uint8_t* in);
func_state_t Func_IO_Toggle(func_ch_t chx);

func_state_t Func_PWM_Set_Duty(func_ch_t chx, uint32_t duty);
func_state_t Func_PWM_Set_Freq(func_ch_t chx, uint32_t freq);
func_state_t Func_PWM_Set_Enable(func_ch_t chx, uint32_t is_enable);

func_state_t Func_ADC_Get_Val(func_ch_t chx, uint16_t* value);
func_state_t Func_ADC_Start_All(void);

func_state_t Func_I2C_Write(func_ch_t chx, uint32_t write_len, uint8_t *write_arr, uint32_t read_len, uint8_t *read_arr);
func_state_t Func_I2C_Read(func_ch_t chx, uint32_t write_len, uint8_t* write_arr, uint32_t read_len, uint8_t* read_arr);

#ifdef __cplusplus
}
#endif
#endif // _FUNC_H
