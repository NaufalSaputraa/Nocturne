import React, { useState } from 'react';
import { Disc3, ListMusic, Music, User } from 'lucide-react';

export interface ArtworkImageProps {
  src?: string | null;
  alt: string;
  className?: string;
  kind?: 'track' | 'album' | 'artist' | 'playlist';
}

export const ArtworkImage: React.FC<ArtworkImageProps> = ({
  src,
  alt,
  className = '',
  kind = 'track',
}) => {
  const [failedSrc, setFailedSrc] = useState<string | null>(null);

  const trimmed = src?.trim() ?? '';
  const failed = failedSrc === trimmed;
  if (!trimmed || failed) {
    const Icon =
      kind === 'artist'
        ? User
        : kind === 'playlist'
          ? ListMusic
          : kind === 'album'
            ? Disc3
            : Music;

    return (
      <span
        aria-label={alt}
        className={`flex items-center justify-center bg-[#27272A] text-[#A1A1AA] ${className}`}
      >
        <Icon aria-hidden="true" className="w-1/2 h-1/2 max-w-6 max-h-6 opacity-80" />
      </span>
    );
  }

  return (
    <img
      src={trimmed}
      alt={alt}
      onError={() => setFailedSrc(trimmed)}
      className={className}
    />
  );
};
