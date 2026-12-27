/** Three drawings of the desktop robot. The button mounts `early` (src/Robot.tsx).
 *  `original` is the can that drawing replaced. `cast` is the gunmetal mesh at
 *  four densities. Neither is imported by the button, so neither enters the
 *  robot chunk. */

export const MOUNTED_ROBOT = 'early';

export const generations = {
  original: {
    id: 'original',
    module: './original.tsx',
  },
  early: {
    id: 'early',
    module: '../Robot.tsx',
    mesh: '../mascot.mjs',
  },
  cast: {
    id: 'cast',
    mounted: false,
    manifest: './cast/manifest.json',
  },
};
