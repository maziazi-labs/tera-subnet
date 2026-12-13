import { describe, expect, it } from 'vitest';
import { NOT_MEASURED, bufferReduction, formatReduction } from '../src/data/format';

describe('the Buffer I/O reduction', () => {
  it('is the share the optimised plan saves of the wasteful plan', () => {
    expect(bufferReduction(1000, 250)).toBeCloseTo(75);
  });

  it('is negative when the optimised plan reads more', () => {
    expect(bufferReduction(1000, 1500)).toBeCloseTo(-50);
  });

  it('is unknown when the wasteful plan has no Buffer I/O', () => {
    expect(bufferReduction(0, 0)).toBeNull();
  });
});

describe('the reduction for the page', () => {
  it('is a percentage', () => {
    expect(formatReduction(1000, 250)).toBe('75.0 %');
  });

  it('says that it is not measured when the fixture is shown', () => {
    expect(formatReduction(0, 0)).toBe(NOT_MEASURED);
  });
});
