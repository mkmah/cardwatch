import { describe, expect, test } from 'vite-plus/test'
import { formatINR, formatINRShort, formatINRWhole, percentChange, splitINR } from './money'

describe('formatINR', () => {
  test('groups lakhs and crores the Indian way, with paise', () => {
    expect(formatINR(12345678)).toBe('₹1,23,456.78')
    expect(formatINR(5012345)).toBe('₹50,123.45')
    expect(formatINR(1234567890)).toBe('₹1,23,45,678.90')
  })

  test('keeps two decimals for whole rupees and small amounts', () => {
    expect(formatINR(0)).toBe('₹0.00')
    expect(formatINR(5)).toBe('₹0.05')
    expect(formatINR(275000)).toBe('₹2,750.00')
  })

  test('signs negative amounts', () => {
    expect(formatINR(-43218)).toBe('-₹432.18')
  })
})

test('formatINRWhole rounds to rupees', () => {
  expect(formatINRWhole(12345678)).toBe('₹1,23,457')
  expect(formatINRWhole(12345649)).toBe('₹1,23,456')
})

test('formatINRShort uses K, L and Cr', () => {
  expect(formatINRShort(45000)).toBe('₹450')
  expect(formatINRShort(4520000)).toBe('₹45.2K')
  expect(formatINRShort(12345678)).toBe('₹1.23L')
  expect(formatINRShort(2100000000)).toBe('₹2.1Cr')
  expect(formatINRShort(10000000)).toBe('₹1L')
})

test('splitINR separates the paise', () => {
  expect(splitINR(12345678)).toEqual({ rupees: '₹1,23,456', paise: '.78' })
})

test('percentChange is null when there was nothing before', () => {
  expect(percentChange(150, 100)).toBe(50)
  expect(percentChange(100, 0)).toBeNull()
})
