/* USER CODE BEGIN Header */
/**
  ******************************************************************************
  * @file           : main.h
  * @brief          : Header for main.c file.
  *                   This file contains the common defines of the application.
  ******************************************************************************
  * @attention
  *
  * Copyright (c) 2024 STMicroelectronics.
  * All rights reserved.
  *
  * This software is licensed under terms that can be found in the LICENSE file
  * in the root directory of this software component.
  * If no LICENSE file comes with this software, it is provided AS-IS.
  *
  ******************************************************************************
  */
/* USER CODE END Header */

/* Define to prevent recursive inclusion -------------------------------------*/
#ifndef __MAIN_H
#define __MAIN_H

#ifdef __cplusplus
extern "C" {
#endif

/* Includes ------------------------------------------------------------------*/
#include "stm32f0xx_hal.h"

/* Private includes ----------------------------------------------------------*/
/* USER CODE BEGIN Includes */

/* USER CODE END Includes */

/* Exported types ------------------------------------------------------------*/
/* USER CODE BEGIN ET */

/* USER CODE END ET */

/* Exported constants --------------------------------------------------------*/
/* USER CODE BEGIN EC */

/* USER CODE END EC */

/* Exported macro ------------------------------------------------------------*/
/* USER CODE BEGIN EM */

/* USER CODE END EM */

/* Exported functions prototypes ---------------------------------------------*/
void Error_Handler(void);

/* USER CODE BEGIN EFP */
extern ADC_HandleTypeDef hadc;
extern I2C_HandleTypeDef hi2c1;
extern TIM_HandleTypeDef htim1;
extern TIM_HandleTypeDef htim3;
extern TIM_HandleTypeDef htim14;
extern TIM_HandleTypeDef htim16;
extern TIM_HandleTypeDef htim17;
/* USER CODE END EFP */

/* Private defines -----------------------------------------------------------*/
#define RST_O_Pin GPIO_PIN_0
#define RST_O_GPIO_Port GPIOA
#define BOOT_O_Pin GPIO_PIN_1
#define BOOT_O_GPIO_Port GPIOA
#define LED_RUN_Pin GPIO_PIN_2
#define LED_RUN_GPIO_Port GPIOA
#define LED_CFG_Pin GPIO_PIN_3
#define LED_CFG_GPIO_Port GPIOA
#define CH1_TIM14CH1_ADC4_Pin GPIO_PIN_4
#define CH1_TIM14CH1_ADC4_GPIO_Port GPIOA
#define USB_ACT_Pin GPIO_PIN_5
#define USB_ACT_GPIO_Port GPIOA
#define CH2_TIM16CH1_ADC6_Pin GPIO_PIN_6
#define CH2_TIM16CH1_ADC6_GPIO_Port GPIOA
#define CH3_TIM17CH1_ADC7_Pin GPIO_PIN_7
#define CH3_TIM17CH1_ADC7_GPIO_Port GPIOA
#define CH4_TIM3CH4_ADC9_Pin GPIO_PIN_1
#define CH4_TIM3CH4_ADC9_GPIO_Port GPIOB
#define IO_3_Pin GPIO_PIN_8
#define IO_3_GPIO_Port GPIOA
#define IO_2_Pin GPIO_PIN_9
#define IO_2_GPIO_Port GPIOA
#define IO_1_Pin GPIO_PIN_10
#define IO_1_GPIO_Port GPIOA
#define IO_0_Pin GPIO_PIN_11
#define IO_0_GPIO_Port GPIOA
#define SW_SWD_Pin GPIO_PIN_12
#define SW_SWD_GPIO_Port GPIOA

/* USER CODE BEGIN Private defines */

/* USER CODE END Private defines */

#ifdef __cplusplus
}
#endif

#endif /* __MAIN_H */
