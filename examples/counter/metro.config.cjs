const path = require('node:path');
const { getConfig } = require('ferrous-native/metro-config');

// The package lives in this repository, outside the app's own folder.
module.exports = getConfig(__dirname, { watchFolders: [path.join(__dirname, '../..')] });
