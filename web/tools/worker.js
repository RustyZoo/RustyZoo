// The tools module in a worker, so that the page is never held: post it a saved zoo (a File, a Blob
// or an ArrayBuffer), it posts back the report, a JSON text. A module that cannot load or that stops
// is the worker's `error` event: start a new worker then.
importScripts('rustyzoo_tools.js');
const tools = RustyzooTools();

const answer = async (data) => {
  const bytes = data instanceof Blob ? await data.arrayBuffer() : data;
  postMessage((await tools).saveReport(new Uint8Array(bytes)));
};
// A rejected promise alone is no `error` event for the page.
onmessage = ({ data }) => answer(data).catch((e) => setTimeout(() => { throw e; }));
