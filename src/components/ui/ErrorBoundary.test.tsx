import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { ErrorBoundary } from './ErrorBoundary';

function Boom({ shouldThrow }: { shouldThrow: boolean }) {
  if (shouldThrow) {
    throw new Error('Test render crash');
  }
  return <div>Recovered Content</div>;
}

describe('ErrorBoundary', () => {
  it('catches render errors and recovers when clicking Recover Panel', () => {
    const spy = vi.spyOn(console, 'error').mockImplementation(() => {});
    let shouldThrow = true;

    const { rerender } = render(
      <ErrorBoundary panelName="Library View">
        <Boom shouldThrow={shouldThrow} />
      </ErrorBoundary>,
    );

    expect(screen.getByRole('alert')).toBeInTheDocument();
    expect(screen.getByText(/Library View could not be displayed/i)).toBeInTheDocument();
    expect(screen.getByText('Test render crash')).toBeInTheDocument();

    shouldThrow = false;
    rerender(
      <ErrorBoundary panelName="Library View">
        <Boom shouldThrow={shouldThrow} />
      </ErrorBoundary>,
    );
    fireEvent.click(screen.getByRole('button', { name: /Recover Panel/i }));

    expect(screen.getByText('Recovered Content')).toBeInTheDocument();
    spy.mockRestore();
  });
});
