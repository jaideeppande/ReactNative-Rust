// Metro settings for Ferrous Native apps.
//
//   module.exports = require('ferrous-native/metro-config').getConfig(__dirname);

const path = require('node:path');

/** Returns a config that you can pass to Metro's `mergeConfig` to change it. */
exports.getConfig = function getConfig(projectRoot, { watchFolders = [] } = {}) {
  return {
    projectRoot,
    watchFolders,
    resolver: {
      platforms: ['android', 'ios'],
      unstable_enablePackageExports: true,
      unstable_conditionNames: ['require', 'react-native'],
    },
    serializer: {
      // Globals must exist before React loads, whatever the app imports first.
      getModulesRunBeforeMainModule: () => [path.join(__dirname, 'dist/setup.js')],
      getPolyfills: () => [],
    },
    transformer: {
      babelTransformerPath: require.resolve('@react-native/metro-babel-transformer'),
      getTransformOptions: async () => ({
        transform: { experimentalImportSupport: false, inlineRequires: false },
      }),
    },
  };
};
