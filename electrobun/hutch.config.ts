// @hutch cli=0.31.0 cottontail=0.7.3
export default {
	scripts: {
		install: ["hutch", "install", "--frozen-lockfile"],
		build: ["hutch", "electrobun", "build", "--env=stable"],
	},
	// The Electrobun release this app is built and tested with.
	electrobun: {
		version: "2.0.8",
	},
};
