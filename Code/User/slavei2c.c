#include "slavei2c.h"

/* 命令为8B */

__IO uint32_t Transfer_Direction;
__IO uint32_t Xfer_Complete;
uint8_t Master_Input;
uint16_t Addr_Match_Code;

/* 收发单缓冲 */
uint8_t i2c_buffer[16];
static slave_cb cb = NULL;

void Slave_Init(uint8_t addr, slave_cb _cb)
{
    cb = _cb;
    hi2c1.Init.OwnAddress1 = addr << 1;
    HAL_I2C_Init(&hi2c1);
    HAL_I2C_EnableListen_IT(&hi2c1);
}

void Slave_Process(void)
{
    if (Master_Input == 1)
    {
        if (Transfer_Direction != 0)
        {
            // HAL_Delay(1);
            /*##- Start the transmission process #####################################*/
            /* While the I2C in reception process, user can transmit data through
                "i2c_buffer" buffer */
            if (HAL_I2C_Slave_Seq_Transmit_DMA(&hi2c1, (uint8_t *) i2c_buffer, 8, I2C_FIRST_AND_LAST_FRAME) != HAL_OK)
            {
                /* Transfer error in transmission process */
                Error_Handler();
            }
        } else
        {
            // HAL_Delay(1);
            /*##- Put I2C peripheral in reception process ###########################*/
            if (HAL_I2C_Slave_Seq_Receive_DMA(&hi2c1, (uint8_t *) i2c_buffer, 8, I2C_FIRST_AND_LAST_FRAME) != HAL_OK)
            {
                /* Transfer error in reception process */
                Error_Handler();
            }
        }
        Master_Input = 0;
    }
    HAL_I2C_EnableListen_IT(&hi2c1);
    if (Xfer_Complete == 1)
    {
        if (cb != NULL)
        {
            cb(Addr_Match_Code);
        }
//        // HAL_Delay(1);
//        /*##- Put I2C peripheral in listen mode process ###########################*/
//        if(HAL_I2C_EnableListen_IT(&hi2c1) != HAL_OK)
//        {
//            /* Transfer error in reception process */
//            Error_Handler();
//        }
        Xfer_Complete =0;
    }
}


/**
  * @brief  Tx Transfer completed callback.
  *   I2cHandle: I2C handle.
  * @note   This example shows a simple way to report end of IT Tx transfer, and
  *         you can add your own implementation.
  * @retval None
  */

void HAL_I2C_SlaveTxCpltCallback(I2C_HandleTypeDef *I2cHandle)
{
    Xfer_Complete = 1;
}


/**
  * @brief  Rx Transfer completed callback.
  *   I2cHandle: I2C handle
  * @note   This example shows a simple way to report end of IT Rx transfer, and
  *         you can add your own implementation.
  * @retval None
  */
void HAL_I2C_SlaveRxCpltCallback(I2C_HandleTypeDef *I2cHandle)
{
    Xfer_Complete = 1;

    // i2c_buffer[0] += 0;
    // i2c_buffer[1] += 1;
    // i2c_buffer[2] += 2;
    // i2c_buffer[3] += 3;
    // i2c_buffer[4] += 4;
    // i2c_buffer[5] += 5;
    // i2c_buffer[6] += 6;
    // i2c_buffer[7] += 7;
}

/**
  * @brief  Slave Address Match callback.
  *   hi2c Pointer to a I2C_HandleTypeDef structure that contains
  *                the configuration information for the specified I2C.
  *   TransferDirection: Master request Transfer Direction (Write/Read), value of @ref I2C_XferOptions_definition
  *   AddrMatchCode: Address Match Code
  * @retval None
  */
void HAL_I2C_AddrCallback(I2C_HandleTypeDef *hi2c, uint8_t TransferDirection, uint16_t AddrMatchCode)
{
    Transfer_Direction = TransferDirection;
    Addr_Match_Code = AddrMatchCode;
    Master_Input = 1;
//  if (Transfer_Direction != 0)
//  {
//     /*##- Start the transmission process #####################################*/
//  /* While the I2C in reception process, user can transmit data through
//     "i2c_buffer" buffer */
//  if (HAL_I2C_Slave_Seq_Transmit_IT(&hi2c1, (uint8_t *)i2c_buffer, TXBUFFERSIZE, I2C_FIRST_AND_LAST_FRAME) != HAL_OK)

//    {
//    /* Transfer error in transmission process */
//    Error_Handler();
//  }

//  }
//  else
//  {

//      /*##- Put I2C peripheral in reception process ###########################*/
//  if (HAL_I2C_Slave_Seq_Receive_IT(&hi2c1, (uint8_t *)i2c_buffer, RXBUFFERSIZE, I2C_FIRST_AND_LAST_FRAME) != HAL_OK)
//    {
//    /* Transfer error in reception process */
//    Error_Handler();
//  }

//  }

}

/**
  * @brief  Listen Complete callback.
  *   hi2c Pointer to a I2C_HandleTypeDef structure that contains
  *                the configuration information for the specified I2C.
  * @retval None
  */
void HAL_I2C_ListenCpltCallback(I2C_HandleTypeDef *hi2c)
{
}

/**
  * @brief  I2C error callbacks.
  *   I2cHandle: I2C handle
  * @note   This example shows a simple way to report transfer error, and you can
  *         add your own implementation.
  * @retval None
  */
void HAL_I2C_ErrorCallback(I2C_HandleTypeDef *I2cHandle)
{
  /** Error_Handler() function is called when error occurs.
    * 1- When Slave doesn't acknowledge its address, Master restarts communication.
    * 2- When Master doesn't acknowledge the last data transferred, Slave doesn't care in this example.
    */
  if (HAL_I2C_GetError(I2cHandle) != HAL_I2C_ERROR_AF)
  {
    Error_Handler();
  }
}
