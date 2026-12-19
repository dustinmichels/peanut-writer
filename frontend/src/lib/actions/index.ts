// The actions: what the menus, the ribbon and the dialogs do to the document.

export { insertCrossRef, refLabel, unlinkCrossRef } from "./crossrefs";
export {
  browseRecent,
  contentChanged,
  fewRecent,
  forgetRecent,
  loadDoc,
  loadSettings,
  newDoc,
  openDoc,
  openRecent,
  openWelcome,
  selectionChanged,
  showRecent,
  showStart,
} from "./documents";
export { applyEquation, equationURL, newEquation } from "./equations";
export {
  exportDocx,
  exportHtml,
  exportPdf,
  packageOf,
  showInFolder,
  showPackageContents,
  syncFiles,
} from "./export";
export { cleanUpPictures } from "./cleanup";
export { menu } from "./menu";
export {
  addFigure,
  addPictureFiles,
  addPictures,
  applyFigure,
  choosePicture,
  choosePictureGrid,
  cropPicture,
  deleteBlock,
  insertImageFiles,
  insertImages,
  renamePictures,
  replacePicture,
} from "./pictures";
export { docsUrl, repoUrl } from "./run";
export {
  autoFormat,
  defaultSettings,
  effectiveSettings,
  reloadIfChanged,
  save,
  saveAs,
  shiftHeadings,
} from "./saving";
export { applyTable } from "./tables";
export {
  customizeTemplate,
  deleteTemplate,
  editTemplate,
  importTemplate,
  openTemplatesFolder,
  openThemeStudio,
  refreshTemplates,
  removeCustomTemplate,
  renameTemplate,
  saveCustomTemplate,
  setMeta,
  setTemplate,
  setTemplateBase,
  setTemplateStyle,
  setTemplateTheme,
  shareTemplate,
  updateTemplateTheme,
} from "./templates";
export { editLink, insertLoremIpsum, newFootnote } from "./text";
export { loadBackup, loadVersion, saveVersion } from "./versions";
export {
  appearance,
  type Appearance,
  focusCurrentSection,
  outlineDepth,
  outlineLevels,
  setOutlineDepth,
  restoreView,
  setAppearance,
  sectionOf,
  toggleFocusSection,
  toggleLineNumbers,
  toggleMarkdown,
  toggleOutline,
  toggleOutlineFocus,
  togglePreview,
  toggleReferencesPane,
  toggleVersions,
} from "./view";
