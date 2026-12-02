import React from 'react';
import { AlertTriangle, RotateCcw } from 'lucide-react';

interface ErrorBoundaryProps {
  panelName: string;
  children: React.ReactNode;
  compact?: boolean;
}

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
}

/**
 * Isolates rendering errors within a single UI panel so playback and sibling panels
 * continue operating even if one view or widget throws unexpectedly.
 */
export class ErrorBoundary extends React.Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = { hasError: false, errorMessage: '' };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      errorMessage: error.message || 'Unexpected rendering error',
    };
  }

  override componentDidCatch(error: Error, info: React.ErrorInfo): void {
    console.error(`[Nocturne ErrorBoundary:${this.props.panelName}]`, error, info);
  }

  handleRecover = (): void => {
    this.setState({ hasError: false, errorMessage: '' });
  };

  override render(): React.ReactNode {
    if (!this.state.hasError) {
      return this.props.children;
    }

    if (this.props.compact) {
      return (
        <div
          role="alert"
          className="flex items-center justify-between gap-3 px-4 py-2 bg-[#1F1F26] border border-[#26262E] rounded-lg text-xs text-[#FAFAFA]"
        >
          <span className="flex items-center gap-2 truncate">
            <AlertTriangle className="w-4 h-4 text-[var(--accent-coral-text)] shrink-0" />
            <span className="truncate">
              {this.props.panelName} encountered an error
            </span>
          </span>
          <button
            type="button"
            onClick={this.handleRecover}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-[#26262E] hover:bg-[#32323D] text-[#FAFAFA] transition-colors shrink-0"
          >
            <RotateCcw className="w-3 h-3" />
            Recover
          </button>
        </div>
      );
    }

    return (
      <div
        role="alert"
        className="flex flex-col items-center justify-center h-full min-h-[180px] p-6 text-center bg-[#111116]/90 border border-[#26262E] rounded-xl m-2"
      >
        <AlertTriangle className="w-8 h-8 text-[var(--accent-coral-text)] mb-3" />
        <h2 className="text-sm font-semibold text-[#FAFAFA] mb-1">
          {this.props.panelName} could not be displayed
        </h2>
        <p className="text-xs text-[#A1A1AA] max-w-md mb-4 break-words">
          {this.state.errorMessage}
        </p>
        <button
          type="button"
          onClick={this.handleRecover}
          className="inline-flex items-center gap-2 px-3.5 py-1.5 rounded-lg bg-[var(--accent-coral-fill)] hover:bg-[var(--accent-coral)] text-white text-xs font-medium transition-colors"
        >
          <RotateCcw className="w-3.5 h-3.5" />
          Recover Panel
        </button>
      </div>
    );
  }
}
