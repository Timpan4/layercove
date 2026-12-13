// Both modern bundles expose the same constructor. The package only ships
// the declaration next to its CommonJS build.
declare module 'simple-keyboard/build/index.modern.esm.js' {
  export { default } from 'simple-keyboard/build/index.modern.js';
}
