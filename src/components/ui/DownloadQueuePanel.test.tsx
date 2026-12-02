import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { DownloadQueuePanel } from './DownloadQueuePanel';
import type { DownloadQueueItem } from '../../types/nocturne';

const SAMPLE_ITEMS: DownloadQueueItem[] = [
  {
    video_id: 'v1',
    title: 'Midnight Echo',
    artist: 'Nocturne',
    thumbnail_url: '',
    quality: 'opus_160',
    downloaded_bytes: 512 * 1024,
    total_bytes: 1024 * 1024,
    status: 'downloading',
    error: null,
  },
  {
    video_id: 'v2',
    title: 'Velvet Rain',
    artist: 'Nocturne',
    thumbnail_url: '',
    quality: 'opus_160',
    downloaded_bytes: 256 * 1024,
    total_bytes: 1024 * 1024,
    status: 'paused',
    error: null,
  },
  {
    video_id: 'v3',
    title: 'Broken Signal',
    artist: 'Nocturne',
    thumbnail_url: '',
    quality: 'opus_160',
    downloaded_bytes: 0,
    total_bytes: null,
    status: 'failed',
    error: 'HTTP 503',
  },
  {
    video_id: 'v4',
    title: 'Done Track',
    artist: 'Nocturne',
    thumbnail_url: '',
    quality: 'opus_160',
    downloaded_bytes: 1024 * 1024,
    total_bytes: 1024 * 1024,
    status: 'completed',
    error: null,
  },
];

describe('DownloadQueuePanel', () => {
  it('renders queue items and invokes pause, resume, retry, cancel, and clear callbacks', () => {
    const onPause = vi.fn();
    const onResume = vi.fn();
    const onRetry = vi.fn();
    const onCancel = vi.fn();
    const onClearFinished = vi.fn();

    render(
      <DownloadQueuePanel
        items={SAMPLE_ITEMS}
        onPause={onPause}
        onResume={onResume}
        onRetry={onRetry}
        onCancel={onCancel}
        onClearFinished={onClearFinished}
      />,
    );

    expect(screen.getByText('Download Queue')).toBeInTheDocument();
    expect(screen.getByText('2/4')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Pause Midnight Echo' }));
    expect(onPause).toHaveBeenCalledWith('v1');

    fireEvent.click(screen.getByRole('button', { name: 'Resume Velvet Rain' }));
    expect(onResume).toHaveBeenCalledWith('v2');

    fireEvent.click(screen.getByRole('button', { name: 'Retry Broken Signal' }));
    expect(onRetry).toHaveBeenCalledWith('v3');

    fireEvent.click(screen.getByRole('button', { name: 'Cancel Velvet Rain' }));
    expect(onCancel).toHaveBeenCalledWith('v2');

    fireEvent.click(screen.getByRole('button', { name: 'Clear Finished' }));
    expect(onClearFinished).toHaveBeenCalledTimes(1);
  });
});
