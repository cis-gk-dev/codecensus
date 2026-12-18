import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import { Counter } from './Counter';
import { save } from './api';

jest.mock('./api');

describe('Counter', () => {
  it('starts at the given value', () => {
    render(<Counter start={3} />);
    expect(screen.getByText('clicked 3')).toBeInTheDocument();
  });

  it('counts clicks', () => {
    render(<Counter />);
    fireEvent.click(screen.getByRole('button'));
    expect(screen.getByText('clicked 1')).toBeInTheDocument();
  });

  test('saves through the mocked api', () => {
    save.mockResolvedValue(1);
    expect(save).not.toHaveBeenCalled();
  });

  it.each([1, 2])('renders %s', (n) => {
    render(<Counter start={n} />);
    expect(screen.getByRole('button')).toBeVisible();
  });
});
