// \0rolldown/runtime.js
var __create = Object.create;
var __defProp = Object.defineProperty;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __getProtoOf = Object.getPrototypeOf;
var __hasOwnProp = Object.prototype.hasOwnProperty;
var __commonJSMin = (cb, mod) => () => (mod || (cb((mod = { exports: {} }).exports, mod, mod.exports), cb = null), mod.exports);
var __copyProps = (to, from, except, desc) => {
	if (from && typeof from === "object" || typeof from === "function") for (var keys = __getOwnPropNames(from), i = 0, n = keys.length, key; i < n; i++) {
		key = keys[i];
		if (!__hasOwnProp.call(to, key) && key !== except) __defProp(to, key, {
			get: ((k) => from[k]).bind(null, key),
			enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable
		});
	}
	return to;
};
var __toESM = (mod, isNodeMode, target) => (target = mod != null ? __create(__getProtoOf(mod)) : {}, __copyProps(isNodeMode || !mod || !mod.__esModule || !__hasOwnProp.call(mod, "default") ? __defProp(target, "default", {
	value: mod,
	enumerable: true
}) : target, mod));
// node_modules/core-js-pure/internals/is-callable.js
var require_is_callable = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var documentAll = typeof document == "object" && document.all;
	module.exports = typeof documentAll == "undefined" && documentAll !== void 0 ? function(argument) {
		return typeof argument == "function" || argument === documentAll;
	} : function(argument) {
		return typeof argument == "function";
	};
}));
// node_modules/core-js-pure/internals/is-object.js
var require_is_object = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isCallable = require_is_callable();
	function isObject(it) {
		"@babel/helpers - typeof";
		return typeof it == "object" ? it !== null : isCallable(it);
	}
	module.exports = isObject;
}));
// node_modules/core-js-pure/internals/is-null-or-undefined.js
var require_is_null_or_undefined = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = function(it) {
		return it === null || it === void 0;
	};
}));
// node_modules/core-js-pure/internals/require-object-coercible.js
var require_require_object_coercible = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isNullOrUndefined = require_is_null_or_undefined();
	var $TypeError = TypeError;
	module.exports = function(it) {
		if (isNullOrUndefined(it)) throw new $TypeError("Can't call method on " + (it === null ? "null" : "undefined"));
		return it;
	};
}));
// node_modules/core-js-pure/internals/to-object.js
var require_to_object = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isObject = require_is_object();
	var requireObjectCoercible = require_require_object_coercible();
	var $Object = Object;
	module.exports = function(argument) {
		requireObjectCoercible(argument);
		return isObject(argument) ? argument : $Object(argument);
	};
}));
// node_modules/core-js-pure/internals/fails.js
var require_fails = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = function(exec) {
		try {
			return !!exec();
		} catch (error) {
			return true;
		}
	};
}));
// node_modules/core-js-pure/internals/function-bind-native.js
var require_function_bind_native = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = !require_fails()(function() {
		var test = function() {}.bind();
		return typeof test != "function" || test.hasOwnProperty("prototype");
	});
}));
// node_modules/core-js-pure/internals/function-uncurry-this.js
var require_function_uncurry_this = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var NATIVE_BIND = require_function_bind_native();
	var FunctionPrototype = Function.prototype;
	var call = FunctionPrototype.call;
	var uncurryThisWithBind = NATIVE_BIND && FunctionPrototype.bind.bind(call);
	module.exports = NATIVE_BIND ? uncurryThisWithBind : function(fn) {
		return function() {
			return call.apply(fn, arguments);
		};
	};
}));
// node_modules/core-js-pure/internals/classof-raw.js
var require_classof_raw = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this();
	var toString = uncurryThis({}.toString);
	var stringSlice = uncurryThis("".slice);
	module.exports = function(it) {
		return stringSlice(toString(it), 8, -1);
	};
}));
// node_modules/core-js-pure/internals/indexed-object.js
var require_indexed_object = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this();
	var fails = require_fails();
	var classof = require_classof_raw();
	var $Object = Object;
	var split = uncurryThis("".split);
	module.exports = fails(function() {
		return !$Object("z").propertyIsEnumerable(0);
	}) ? function(it) {
		return classof(it) === "String" ? split(it, "") : $Object(it);
	} : $Object;
}));
// node_modules/core-js-pure/internals/to-indexed-object.js
var require_to_indexed_object = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var toObject = require_to_object();
	var IndexedObject = require_indexed_object();
	var requireObjectCoercible = require_require_object_coercible();
	module.exports = IndexedObject === Object ? toObject : function(it) {
		return IndexedObject(requireObjectCoercible(it));
	};
}));
// node_modules/core-js-pure/internals/math-trunc.js
var require_math_trunc = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var ceil = Math.ceil;
	var floor = Math.floor;
	module.exports = Math.trunc || function trunc(x) {
		var n = +x;
		return (n > 0 ? floor : ceil)(n);
	};
}));
// node_modules/core-js-pure/internals/to-integer-or-infinity.js
var require_to_integer_or_infinity = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var trunc = require_math_trunc();
	module.exports = function(argument) {
		var number = +argument;
		return number !== number || number === 0 ? 0 : trunc(number);
	};
}));
// node_modules/core-js-pure/internals/to-length.js
var require_to_length = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var toIntegerOrInfinity = require_to_integer_or_infinity();
	var min = Math.min;
	module.exports = function(argument) {
		var len = toIntegerOrInfinity(argument);
		return len > 0 ? min(len, 9007199254740991) : 0;
	};
}));
// node_modules/core-js-pure/internals/length-of-array-like.js
var require_length_of_array_like = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var toLength = require_to_length();
	module.exports = function(obj) {
		return toLength(obj.length);
	};
}));
// node_modules/core-js-pure/internals/add-to-unscopables.js
var require_add_to_unscopables = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = function() {};
}));
// node_modules/core-js-pure/internals/iterators.js
var require_iterators = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = Object.create ? Object.create(null) : {};
}));
// node_modules/core-js-pure/internals/global-this.js
var require_global_this = /* @__PURE__ */ __commonJSMin(((exports, module, this$1) => {
	var check = function(it) {
		return it && it.Math === Math && it;
	};
	module.exports = check(typeof globalThis == "object" && globalThis) || check(typeof window == "object" && window) || check(typeof self == "object" && self) || check(typeof global == "object" && global) || check(typeof this$1 == "object" && this$1) || (function() {
		return this;
	})() || Function("return this")();
}));
// node_modules/core-js-pure/internals/weak-map-basic-detection.js
var require_weak_map_basic_detection = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var isCallable = require_is_callable();
	var WeakMap = globalThis.WeakMap;
	module.exports = isCallable(WeakMap) && /native code/.test(String(WeakMap));
}));
// node_modules/core-js-pure/internals/descriptors.js
var require_descriptors = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = !require_fails()(function() {
		return Object.defineProperty({}, 1, { get: function() {
			return 7;
		} })[1] !== 7;
	});
}));
// node_modules/core-js-pure/internals/document-create-element.js
var require_document_create_element = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var isObject = require_is_object();
	var document = globalThis.document;
	var EXISTS = isObject(document) && isObject(document.createElement);
	module.exports = function(it) {
		return EXISTS ? document.createElement(it) : {};
	};
}));
// node_modules/core-js-pure/internals/ie8-dom-define.js
var require_ie8_dom_define = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var fails = require_fails();
	var createElement = require_document_create_element();
	module.exports = !DESCRIPTORS && !fails(function() {
		return Object.defineProperty(createElement("div"), "a", { get: function() {
			return 7;
		} }).a !== 7;
	});
}));
// node_modules/core-js-pure/internals/v8-prototype-define-bug.js
var require_v8_prototype_define_bug = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var fails = require_fails();
	module.exports = DESCRIPTORS && fails(function() {
		return Object.defineProperty(function() {}, "prototype", {
			value: 42,
			writable: false
		}).prototype !== 42;
	});
}));
// node_modules/core-js-pure/internals/an-object.js
var require_an_object = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isObject = require_is_object();
	var $String = String;
	var $TypeError = TypeError;
	module.exports = function(argument) {
		if (isObject(argument)) return argument;
		throw new $TypeError($String(argument) + " is not an object");
	};
}));
// node_modules/core-js-pure/internals/function-call.js
var require_function_call = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var NATIVE_BIND = require_function_bind_native();
	var call = Function.prototype.call;
	module.exports = NATIVE_BIND ? call.bind(call) : function() {
		return call.apply(call, arguments);
	};
}));
// node_modules/core-js-pure/internals/path.js
var require_path = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = {};
}));
// node_modules/core-js-pure/internals/get-built-in.js
var require_get_built_in = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var path = require_path();
	var globalThis = require_global_this();
	var isCallable = require_is_callable();
	var aFunction = function(variable) {
		return isCallable(variable) ? variable : void 0;
	};
	module.exports = function(namespace, method) {
		return arguments.length < 2 ? aFunction(path[namespace]) || aFunction(globalThis[namespace]) : path[namespace] && path[namespace][method] || globalThis[namespace] && globalThis[namespace][method];
	};
}));
// node_modules/core-js-pure/internals/has-own-property.js
var require_has_own_property = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this();
	var requireObjectCoercible = require_require_object_coercible();
	var hasOwnProperty = uncurryThis({}.hasOwnProperty);
	module.exports = function hasOwn(it, key) {
		return hasOwnProperty(requireObjectCoercible(it), key);
	};
}));
// node_modules/core-js-pure/internals/object-is-prototype-of.js
var require_object_is_prototype_of = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = require_function_uncurry_this()({}.isPrototypeOf);
}));
// node_modules/core-js-pure/internals/is-pure.js
var require_is_pure = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = true;
}));
// node_modules/core-js-pure/internals/define-global-property.js
var require_define_global_property = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var defineProperty = Object.defineProperty;
	module.exports = function(key, value) {
		try {
			defineProperty(globalThis, key, {
				value,
				configurable: true,
				writable: true
			});
		} catch (error) {
			globalThis[key] = value;
		}
		return value;
	};
}));
// node_modules/core-js-pure/internals/shared-store.js
var require_shared_store = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var IS_PURE = require_is_pure();
	var globalThis = require_global_this();
	var defineGlobalProperty = require_define_global_property();
	var SHARED = "__core-js_shared__";
	var store = module.exports = globalThis[SHARED] || defineGlobalProperty(SHARED, {});
	(store.versions || (store.versions = [])).push({
		version: "3.52.0",
		mode: IS_PURE ? "pure" : "global",
		copyright: "© 2013–2025 Denis Pushkarev (zloirock.ru), 2025–2026 CoreJS Company (core-js.io). All rights reserved.",
		license: "https://github.com/zloirock/core-js/blob/v3.52.0/LICENSE",
		source: "https://github.com/zloirock/core-js"
	});
}));
// node_modules/core-js-pure/internals/environment-user-agent.js
var require_environment_user_agent = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var navigator = require_global_this().navigator;
	var userAgent = navigator && navigator.userAgent;
	module.exports = userAgent ? String(userAgent) : "";
}));
// node_modules/core-js-pure/internals/environment.js
var require_environment = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var userAgent = require_environment_user_agent();
	var classof = require_classof_raw();
	var userAgentStartsWith = function(string) {
		return userAgent.slice(0, string.length) === string;
	};
	module.exports = (function() {
		if (userAgentStartsWith("Bun/")) return "BUN";
		if (userAgentStartsWith("Cloudflare-Workers")) return "CLOUDFLARE";
		if (userAgentStartsWith("Deno/")) return "DENO";
		if (userAgentStartsWith("Node.js/")) return "NODE";
		if (globalThis.Bun && typeof Bun.version == "string") return "BUN";
		if (globalThis.Deno && typeof Deno.version == "object") return "DENO";
		if (classof(globalThis.process) === "process") return "NODE";
		if (globalThis.window && globalThis.document) return "BROWSER";
		if ("ScriptApp" in globalThis && "Utilities" in globalThis) return "GAS";
		return "REST";
	})();
}));
// node_modules/core-js-pure/internals/environment-v8-version.js
var require_environment_v8_version = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var userAgent = require_environment_user_agent();
	var ENVIRONMENT = require_environment();
	var process = globalThis.process;
	var Deno = globalThis.Deno;
	var versions = process && process.versions || Deno && Deno.version;
	var v8 = versions && ENVIRONMENT !== "BUN" && versions.v8;
	var match;
	var version;
	if (v8) {
		match = v8.split(".");
		version = match[0] > 0 && match[0] < 4 ? 1 : +(match[0] + match[1]);
	}
	if (!version && userAgent && !/Ladybird\//.test(userAgent)) {
		match = userAgent.match(/Edge\/(\d+)/);
		if (!match || match[1] >= 74) {
			match = userAgent.match(/Chrome\/(\d+)/);
			if (match) version = +match[1];
		}
	}
	module.exports = version;
}));
// node_modules/core-js-pure/internals/symbol-constructor-detection.js
var require_symbol_constructor_detection = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var V8_VERSION = require_environment_v8_version();
	var fails = require_fails();
	var $String = require_global_this().String;
	module.exports = !!Object.getOwnPropertySymbols && !fails(function() {
		var symbol = Symbol("symbol detection");
		return !$String(symbol) || !(Object(symbol) instanceof Symbol) || !Symbol.sham && V8_VERSION && V8_VERSION < 41;
	});
}));
// node_modules/core-js-pure/internals/use-symbol-as-uid.js
var require_use_symbol_as_uid = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var NATIVE_SYMBOL = require_symbol_constructor_detection();
	function canUseSymbol() {
		"@babel/helpers - typeof";
		return !Symbol.sham && typeof Symbol.iterator == "symbol";
	}
	module.exports = NATIVE_SYMBOL && canUseSymbol();
}));
// node_modules/core-js-pure/internals/is-symbol.js
var require_is_symbol = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var getBuiltIn = require_get_built_in();
	var hasOwn = require_has_own_property();
	var isObject = require_is_object();
	var isPrototypeOf = require_object_is_prototype_of();
	var shared = require_shared_store();
	var NATIVE_SYMBOL = require_symbol_constructor_detection();
	var USE_SYMBOL_AS_UID = require_use_symbol_as_uid();
	function isNativeSymbol(it) {
		"@babel/helpers - typeof";
		return typeof it == "symbol";
	}
	module.exports = USE_SYMBOL_AS_UID ? isNativeSymbol : function(it) {
		if (typeof it === "string") {
			var wks = shared.wks;
			for (var name in wks) if (hasOwn(wks, name) && wks[name] === it) return true;
			return false;
		}
		if (!isObject(it)) return false;
		if (shared.symbols) {
			var state = shared.state && shared.state.get(it);
			var key = shared.keys && shared.keys.state;
			if (!state && key && hasOwn(it, key)) state = it[key];
			return !!state && state.type === "Symbol" && state.facade === it;
		}
		var $Symbol = NATIVE_SYMBOL && getBuiltIn("Symbol");
		return !!$Symbol && isPrototypeOf($Symbol.prototype, it);
	};
}));
// node_modules/core-js-pure/internals/try-to-string.js
var require_try_to_string = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var $String = String;
	module.exports = function(argument) {
		try {
			return $String(argument);
		} catch (error) {
			return "Object";
		}
	};
}));
// node_modules/core-js-pure/internals/a-callable.js
var require_a_callable = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isCallable = require_is_callable();
	var tryToString = require_try_to_string();
	var $TypeError = TypeError;
	module.exports = function(argument) {
		if (isCallable(argument)) return argument;
		throw new $TypeError(tryToString(argument) + " is not a function");
	};
}));
// node_modules/core-js-pure/internals/get-method.js
var require_get_method = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var aCallable = require_a_callable();
	var isNullOrUndefined = require_is_null_or_undefined();
	module.exports = function(V, P) {
		var func = V[P];
		return isNullOrUndefined(func) ? void 0 : aCallable(func);
	};
}));
// node_modules/core-js-pure/internals/ordinary-to-primitive.js
var require_ordinary_to_primitive = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var call = require_function_call();
	var isCallable = require_is_callable();
	var isObject = require_is_object();
	var $TypeError = TypeError;
	module.exports = function(input, pref) {
		var fn, val;
		if (pref === "string" && isCallable(fn = input.toString) && !isObject(val = call(fn, input))) return val;
		if (isCallable(fn = input.valueOf) && !isObject(val = call(fn, input))) return val;
		if (pref !== "string" && isCallable(fn = input.toString) && !isObject(val = call(fn, input))) return val;
		throw new $TypeError("Can't convert object to primitive value");
	};
}));
// node_modules/core-js-pure/internals/shared.js
var require_shared = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var store = require_shared_store();
	var create = Object.create || Object;
	module.exports = function(key, value) {
		return store[key] || (store[key] = value || create(null));
	};
}));
// node_modules/core-js-pure/internals/uid.js
var require_uid = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this();
	var id = 0;
	var postfix = Math.random();
	var toString = uncurryThis(1.1.toString);
	module.exports = function(key) {
		return "Symbol(" + (key === void 0 ? "" : key) + ")_" + toString(++id + postfix, 36);
	};
}));
// node_modules/core-js-pure/internals/well-known-symbol.js
var require_well_known_symbol = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var shared = require_shared();
	var hasOwn = require_has_own_property();
	var uid = require_uid();
	var NATIVE_SYMBOL = require_symbol_constructor_detection();
	var USE_SYMBOL_AS_UID = require_use_symbol_as_uid();
	var Symbol = globalThis.Symbol;
	var WellKnownSymbolsStore = shared("wks");
	var createWellKnownSymbol = USE_SYMBOL_AS_UID ? Symbol["for"] || Symbol : Symbol && Symbol.withoutSetter || uid;
	module.exports = function(name) {
		if (!hasOwn(WellKnownSymbolsStore, name)) WellKnownSymbolsStore[name] = NATIVE_SYMBOL && hasOwn(Symbol, name) ? Symbol[name] : createWellKnownSymbol("Symbol." + name);
		return WellKnownSymbolsStore[name];
	};
}));
// node_modules/core-js-pure/internals/to-primitive.js
var require_to_primitive = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var call = require_function_call();
	var isObject = require_is_object();
	var isSymbol = require_is_symbol();
	var getMethod = require_get_method();
	var ordinaryToPrimitive = require_ordinary_to_primitive();
	var wellKnownSymbol = require_well_known_symbol();
	var $TypeError = TypeError;
	var TO_PRIMITIVE = wellKnownSymbol("toPrimitive");
	module.exports = function(input, pref) {
		if (!isObject(input) || isSymbol(input)) return input;
		var exoticToPrim = getMethod(input, TO_PRIMITIVE);
		var result;
		if (exoticToPrim !== void 0) {
			if (pref === void 0) pref = "default";
			result = call(exoticToPrim, input, pref);
			if (!isObject(result) || isSymbol(result)) return result;
			throw new $TypeError("Can't convert object to primitive value");
		}
		if (pref === void 0) pref = "number";
		return ordinaryToPrimitive(input, pref);
	};
}));
// node_modules/core-js-pure/internals/to-property-key.js
var require_to_property_key = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var toPrimitive = require_to_primitive();
	var isSymbol = require_is_symbol();
	var $String = String;
	module.exports = function(argument) {
		var key = toPrimitive(argument, "string");
		return isSymbol(key) ? key : $String(key);
	};
}));
// node_modules/core-js-pure/internals/object-define-property.js
var require_object_define_property = /* @__PURE__ */ __commonJSMin(((exports) => {
	var DESCRIPTORS = require_descriptors();
	var IE8_DOM_DEFINE = require_ie8_dom_define();
	var V8_PROTOTYPE_DEFINE_BUG = require_v8_prototype_define_bug();
	var anObject = require_an_object();
	var toPropertyKey = require_to_property_key();
	var $TypeError = TypeError;
	var $defineProperty = Object.defineProperty;
	var $getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
	var ENUMERABLE = "enumerable";
	var CONFIGURABLE = "configurable";
	var WRITABLE = "writable";
	exports.f = DESCRIPTORS ? V8_PROTOTYPE_DEFINE_BUG ? function defineProperty(O, P, Attributes) {
		anObject(O);
		P = toPropertyKey(P);
		anObject(Attributes);
		if (typeof O === "function" && P === "prototype" && "value" in Attributes && WRITABLE in Attributes && !Attributes[WRITABLE]) {
			var current = $getOwnPropertyDescriptor(O, P);
			if (current && current[WRITABLE]) {
				O[P] = Attributes.value;
				Attributes = {
					configurable: CONFIGURABLE in Attributes ? Attributes[CONFIGURABLE] : current[CONFIGURABLE],
					enumerable: ENUMERABLE in Attributes ? Attributes[ENUMERABLE] : current[ENUMERABLE],
					writable: false
				};
			}
		}
		return $defineProperty(O, P, Attributes);
	} : $defineProperty : function defineProperty(O, P, Attributes) {
		anObject(O);
		P = toPropertyKey(P);
		anObject(Attributes);
		if (IE8_DOM_DEFINE) try {
			return $defineProperty(O, P, Attributes);
		} catch (error) {}
		if ("get" in Attributes || "set" in Attributes) throw new $TypeError("Accessors not supported");
		if ("value" in Attributes) O[P] = Attributes.value;
		return O;
	};
}));
// node_modules/core-js-pure/internals/create-property-descriptor.js
var require_create_property_descriptor = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = function(bitmap, value) {
		return {
			enumerable: !(bitmap & 1),
			configurable: !(bitmap & 2),
			writable: !(bitmap & 4),
			value
		};
	};
}));
// node_modules/core-js-pure/internals/create-non-enumerable-property.js
var require_create_non_enumerable_property = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var definePropertyModule = require_object_define_property();
	var createPropertyDescriptor = require_create_property_descriptor();
	module.exports = DESCRIPTORS ? function(object, key, value) {
		return definePropertyModule.f(object, key, createPropertyDescriptor(1, value));
	} : function(object, key, value) {
		object[key] = value;
		return object;
	};
}));
// node_modules/core-js-pure/internals/shared-key.js
var require_shared_key = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var shared = require_shared();
	var uid = require_uid();
	var keys = shared("keys");
	module.exports = function(key) {
		return keys[key] || (keys[key] = uid(key));
	};
}));
// node_modules/core-js-pure/internals/hidden-keys.js
var require_hidden_keys = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = Object.create ? Object.create(null) : {};
}));
// node_modules/core-js-pure/internals/internal-state.js
var require_internal_state = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var NATIVE_WEAK_MAP = require_weak_map_basic_detection();
	var globalThis = require_global_this();
	var isObject = require_is_object();
	var createNonEnumerableProperty = require_create_non_enumerable_property();
	var hasOwn = require_has_own_property();
	var shared = require_shared_store();
	var sharedKey = require_shared_key();
	var hiddenKeys = require_hidden_keys();
	var OBJECT_ALREADY_INITIALIZED = "Object already initialized";
	var TypeError = globalThis.TypeError;
	var WeakMap = globalThis.WeakMap;
	var set;
	var get;
	var has;
	var enforce = function(it) {
		return has(it) ? get(it) : set(it, {});
	};
	var getterFor = function(TYPE) {
		return function(it) {
			var state;
			if (!isObject(it) || (state = get(it)).type !== TYPE) throw new TypeError("Incompatible receiver, " + TYPE + " required");
			return state;
		};
	};
	if (NATIVE_WEAK_MAP || shared.state) {
		var store = shared.state || (shared.state = new WeakMap());
		store.get = store.get;
		store.has = store.has;
		store.set = store.set;
		set = function(it, metadata) {
			if (store.has(it)) throw new TypeError(OBJECT_ALREADY_INITIALIZED);
			metadata.facade = it;
			store.set(it, metadata);
			return metadata;
		};
		get = function(it) {
			return store.get(it) || {};
		};
		has = function(it) {
			return store.has(it);
		};
	} else {
		var STATE = sharedKey("state");
		hiddenKeys[STATE] = true;
		set = function(it, metadata) {
			if (hasOwn(it, STATE)) throw new TypeError(OBJECT_ALREADY_INITIALIZED);
			metadata.facade = it;
			createNonEnumerableProperty(it, STATE, metadata);
			return metadata;
		};
		get = function(it) {
			return hasOwn(it, STATE) ? it[STATE] : {};
		};
		has = function(it) {
			return hasOwn(it, STATE);
		};
	}
	module.exports = {
		set,
		get,
		has,
		enforce,
		getterFor
	};
}));
// node_modules/core-js-pure/internals/function-apply.js
var require_function_apply = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var NATIVE_BIND = require_function_bind_native();
	var FunctionPrototype = Function.prototype;
	var apply = FunctionPrototype.apply;
	var call = FunctionPrototype.call;
	module.exports = typeof Reflect == "object" && Reflect.apply || (NATIVE_BIND ? call.bind(apply) : function() {
		return call.apply(apply, arguments);
	});
}));
// node_modules/core-js-pure/internals/function-uncurry-this-clause.js
var require_function_uncurry_this_clause = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var classofRaw = require_classof_raw();
	var uncurryThis = require_function_uncurry_this();
	module.exports = function(fn) {
		if (classofRaw(fn) === "Function") return uncurryThis(fn);
	};
}));
// node_modules/core-js-pure/internals/object-property-is-enumerable.js
var require_object_property_is_enumerable = /* @__PURE__ */ __commonJSMin(((exports) => {
	var $propertyIsEnumerable = {}.propertyIsEnumerable;
	var getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
	exports.f = getOwnPropertyDescriptor && !$propertyIsEnumerable.call({ 1: 2 }, 1) ? function propertyIsEnumerable(V) {
		var descriptor = getOwnPropertyDescriptor(this, V);
		return !!descriptor && descriptor.enumerable;
	} : $propertyIsEnumerable;
}));
// node_modules/core-js-pure/internals/object-get-own-property-descriptor.js
var require_object_get_own_property_descriptor = /* @__PURE__ */ __commonJSMin(((exports) => {
	var DESCRIPTORS = require_descriptors();
	var call = require_function_call();
	var propertyIsEnumerableModule = require_object_property_is_enumerable();
	var createPropertyDescriptor = require_create_property_descriptor();
	var toIndexedObject = require_to_indexed_object();
	var toPropertyKey = require_to_property_key();
	var hasOwn = require_has_own_property();
	var IE8_DOM_DEFINE = require_ie8_dom_define();
	var $getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
	exports.f = DESCRIPTORS ? $getOwnPropertyDescriptor : function getOwnPropertyDescriptor(O, P) {
		O = toIndexedObject(O);
		P = toPropertyKey(P);
		if (IE8_DOM_DEFINE) try {
			return $getOwnPropertyDescriptor(O, P);
		} catch (error) {}
		if (hasOwn(O, P)) return createPropertyDescriptor(!call(propertyIsEnumerableModule.f, O, P), O[P]);
	};
}));
// node_modules/core-js-pure/internals/is-forced.js
var require_is_forced = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var fails = require_fails();
	var isCallable = require_is_callable();
	var replacement = /#|\.prototype\./;
	var isForced = function(feature, detection) {
		var value = data[normalize(feature)];
		return value === POLYFILL ? true : value === NATIVE ? false : isCallable(detection) ? fails(detection) : !!detection;
	};
	var normalize = isForced.normalize = function(string) {
		return String(string).replace(replacement, ".").toLowerCase();
	};
	var data = isForced.data = {};
	var NATIVE = isForced.NATIVE = "N";
	var POLYFILL = isForced.POLYFILL = "P";
	module.exports = isForced;
}));
// node_modules/core-js-pure/internals/function-bind-context.js
var require_function_bind_context = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this_clause();
	var aCallable = require_a_callable();
	var NATIVE_BIND = require_function_bind_native();
	var bind = uncurryThis(uncurryThis.bind);
	module.exports = function(fn, that) {
		aCallable(fn);
		return that === void 0 ? fn : NATIVE_BIND ? bind(fn, that) : function() {
			return fn.apply(that, arguments);
		};
	};
}));
// node_modules/core-js-pure/internals/define-built-in.js
var require_define_built_in = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var definePropertyModule = require_object_define_property();
	module.exports = function(target, key, value, options) {
		if (!options) options = {};
		return definePropertyModule.f(target, key, {
			value,
			enumerable: !!options.enumerable,
			configurable: !options.nonConfigurable,
			writable: !options.nonWritable
		});
	};
}));
// node_modules/core-js-pure/internals/v8-names-order-bug.js
var require_v8_names_order_bug = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var fails = require_fails();
	module.exports = DESCRIPTORS && fails(function() {
		var object = { _: 0 };
		var keys = "qwertyuiopasdfghjklz";
		var index = 0;
		while (index < keys.length) object[keys.charAt(index)] = index++;
		delete object._;
		return Object.getOwnPropertyNames(object).join("") !== keys;
	});
}));
// node_modules/core-js-pure/internals/array-has-index.js
var require_array_has_index = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var $String = String;
	var NEEDS_STRING = true;
	try {
		var array = [];
		var prototype = { 0: 1 };
		var setPrototypeOf = Object.setPrototypeOf;
		if (setPrototypeOf) setPrototypeOf(array, prototype);
		else array.__proto__ = prototype;
		NEEDS_STRING = "0" in array ? !(0 in array) : "0" in { __proto__: prototype };
	} catch (error) {}
	module.exports = function(object, index) {
		return (NEEDS_STRING ? $String(index) : index) in object;
	};
}));
// node_modules/core-js-pure/internals/to-absolute-index.js
var require_to_absolute_index = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var toIntegerOrInfinity = require_to_integer_or_infinity();
	var max = Math.max;
	var min = Math.min;
	module.exports = function(index, length) {
		var integer = toIntegerOrInfinity(index);
		return integer < 0 ? max(integer + length, 0) : min(integer, length);
	};
}));
// node_modules/core-js-pure/internals/array-includes.js
var require_array_includes = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var hasIndex = require_array_has_index();
	var toIndexedObject = require_to_indexed_object();
	var toAbsoluteIndex = require_to_absolute_index();
	var lengthOfArrayLike = require_length_of_array_like();
	var createMethod = function(IS_INCLUDES) {
		return function($this, el, fromIndex) {
			var O = toIndexedObject($this);
			var length = lengthOfArrayLike(O);
			if (length === 0) return !IS_INCLUDES && -1;
			var index = toAbsoluteIndex(fromIndex, length);
			var value;
			if (IS_INCLUDES && el !== el) while (length > index) {
				value = O[index++];
				if (value !== value) return true;
			}
			else for (; length > index; index++) if ((IS_INCLUDES || hasIndex(O, index)) && O[index] === el) return IS_INCLUDES || index || 0;
			return !IS_INCLUDES && -1;
		};
	};
	module.exports = {
		includes: createMethod(true),
		indexOf: createMethod(false)
	};
}));
// node_modules/core-js-pure/internals/object-keys-internal.js
var require_object_keys_internal = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this();
	var hasOwn = require_has_own_property();
	var toIndexedObject = require_to_indexed_object();
	var indexOf = require_array_includes().indexOf;
	var hiddenKeys = require_hidden_keys();
	var push = uncurryThis([].push);
	module.exports = function(object, names) {
		var O = toIndexedObject(object);
		var i = 0;
		var result = [];
		var key;
		for (key in O) !hasOwn(hiddenKeys, key) && hasOwn(O, key) && push(result, key);
		while (names.length > i) if (hasOwn(O, key = names[i++])) ~indexOf(result, key) || push(result, key);
		return result;
	};
}));
// node_modules/core-js-pure/internals/enum-bug-keys.js
var require_enum_bug_keys = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = [
		"constructor",
		"hasOwnProperty",
		"isPrototypeOf",
		"propertyIsEnumerable",
		"toLocaleString",
		"toString",
		"valueOf"
	];
}));
// node_modules/core-js-pure/internals/object-get-own-property-names.js
var require_object_get_own_property_names = /* @__PURE__ */ __commonJSMin(((exports) => {
	var fails = require_fails();
	var getBuiltIn = require_get_built_in();
	var toIndexedObject = require_to_indexed_object();
	var internalObjectKeys = require_object_keys_internal();
	var enumBugKeys = require_enum_bug_keys();
	var nativeGetOwnPropertyNames = Object.getOwnPropertyNames;
	var ownKeys = getBuiltIn("Reflect", "ownKeys");
	var Proxy = getBuiltIn("Proxy");
	var iterator = Proxy && getBuiltIn("Symbol", "iterator");
	var hiddenKeys = enumBugKeys.concat("length", "prototype");
	exports.f = ownKeys && typeof iterator == "symbol" && !fails(function() {
		var proxy = new Proxy({}, { ownKeys: function() {
			return [iterator];
		} });
		return !fails(function() {
			return nativeGetOwnPropertyNames(proxy).length;
		}) || ownKeys(proxy)[0] !== iterator;
	}) ? function getOwnPropertyNames(O) {
		var keys = ownKeys(toIndexedObject(O));
		var length = 0;
		for (var i = 0; i < keys.length; i++) if (typeof keys[i] == "string") keys[length++] = keys[i];
		keys.length = length;
		return keys;
	} : nativeGetOwnPropertyNames || function getOwnPropertyNames(O) {
		return internalObjectKeys(O, hiddenKeys);
	};
}));
// node_modules/core-js-pure/internals/object-get-own-property-symbols.js
var require_object_get_own_property_symbols = /* @__PURE__ */ __commonJSMin(((exports) => {
	exports.f = Object.getOwnPropertySymbols;
}));
// node_modules/core-js-pure/internals/own-keys.js
var require_own_keys = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var uncurryThis = require_function_uncurry_this();
	var V8_NAMES_ORDER_BUG = require_v8_names_order_bug();
	var getOwnPropertyNamesModule = require_object_get_own_property_names();
	var getOwnPropertySymbolsModule = require_object_get_own_property_symbols();
	var anObject = require_an_object();
	var result = globalThis.Reflect && globalThis.Reflect.ownKeys;
	if (!result) {
		var $String = String;
		var concat = uncurryThis([].concat);
		var nativeObjectKeys = Object.keys;
		var nativeObjectCreate = Object.create;
		var hasOrderedNames = function(it, names) {
			var length = names.length;
			if (length < 2) return true;
			var key = names[length - 2];
			var number = key >>> 0;
			if ($String(number) === key && number !== 4294967295) return true;
			var keys = nativeObjectKeys(it);
			if (keys.length !== length) return false;
			for (var index = 0; index < length; index++) if (names[index] !== keys[index]) return false;
			return true;
		};
		result = function ownKeys(it) {
			anObject(it);
			var names = getOwnPropertyNamesModule.f(it);
			var getOwnPropertySymbols = getOwnPropertySymbolsModule.f;
			var symbols = getOwnPropertySymbols ? getOwnPropertySymbols(it) : null;
			if (V8_NAMES_ORDER_BUG && it !== globalThis) {
				var namesOrdered = hasOrderedNames(it, names);
				var symbolsUnordered = symbols && symbols.length > 1;
				if (!namesOrdered || symbolsUnordered) {
					nativeObjectCreate(it);
					if (!namesOrdered) names = getOwnPropertyNamesModule.f(it);
					if (symbolsUnordered) symbols = getOwnPropertySymbols(it);
				}
			}
			return symbols && symbols.length ? concat(names, symbols) : names;
		};
	}
	module.exports = result;
}));
// node_modules/core-js-pure/internals/copy-constructor-properties.js
var require_copy_constructor_properties = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var hasOwn = require_has_own_property();
	var ownKeys = require_own_keys();
	var getOwnPropertyDescriptorModule = require_object_get_own_property_descriptor();
	var definePropertyModule = require_object_define_property();
	module.exports = function(target, source, exceptions) {
		var keys = ownKeys(source);
		var defineProperty = definePropertyModule.f;
		var getOwnPropertyDescriptor = getOwnPropertyDescriptorModule.f;
		for (var i = 0; i < keys.length; i++) {
			var key = keys[i];
			if (!hasOwn(target, key) && !(exceptions && hasOwn(exceptions, key))) defineProperty(target, key, getOwnPropertyDescriptor(source, key));
		}
	};
}));
// node_modules/core-js-pure/internals/function-uncurry-this-accessor.js
var require_function_uncurry_this_accessor = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this();
	var aCallable = require_a_callable();
	module.exports = function(object, key, method) {
		try {
			return uncurryThis(aCallable(Object.getOwnPropertyDescriptor(object, key)[method]));
		} catch (error) {}
	};
}));
// node_modules/core-js-pure/internals/is-possible-prototype.js
var require_is_possible_prototype = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isObject = require_is_object();
	module.exports = function(argument) {
		return isObject(argument) || argument === null;
	};
}));
// node_modules/core-js-pure/internals/a-possible-prototype.js
var require_a_possible_prototype = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isPossiblePrototype = require_is_possible_prototype();
	var $String = String;
	var $TypeError = TypeError;
	module.exports = function(argument) {
		if (isPossiblePrototype(argument)) return argument;
		throw new $TypeError("Can't set " + $String(argument) + " as a prototype");
	};
}));
// node_modules/core-js-pure/internals/object-set-prototype-of.js
var require_object_set_prototype_of = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThisAccessor = require_function_uncurry_this_accessor();
	var isObject = require_is_object();
	var requireObjectCoercible = require_require_object_coercible();
	var aPossiblePrototype = require_a_possible_prototype();
	module.exports = Object.setPrototypeOf || ("__proto__" in {} ? function() {
		var CORRECT_SETTER = false;
		var test = {};
		var setter;
		try {
			setter = uncurryThisAccessor(Object.prototype, "__proto__", "set");
			setter(test, []);
			CORRECT_SETTER = test instanceof Array;
		} catch (error) {}
		return function setPrototypeOf(O, proto) {
			requireObjectCoercible(O);
			aPossiblePrototype(proto);
			if (!isObject(O)) return O;
			if (CORRECT_SETTER) setter(O, proto);
			else O.__proto__ = proto;
			return O;
		};
	}() : void 0);
}));
// node_modules/core-js-pure/internals/inherit-if-required.js
var require_inherit_if_required = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isCallable = require_is_callable();
	var isObject = require_is_object();
	var setPrototypeOf = require_object_set_prototype_of();
	module.exports = function($this, dummy, Wrapper) {
		var NewTarget, NewTargetPrototype;
		if (setPrototypeOf && isCallable(NewTarget = dummy.constructor) && NewTarget !== Wrapper && isObject(NewTargetPrototype = NewTarget.prototype) && NewTargetPrototype !== Wrapper.prototype) setPrototypeOf($this, NewTargetPrototype);
		return $this;
	};
}));
// node_modules/core-js-pure/internals/export.js
var require_export = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var apply = require_function_apply();
	var uncurryThis = require_function_uncurry_this_clause();
	var isCallable = require_is_callable();
	var getOwnPropertyDescriptor = require_object_get_own_property_descriptor().f;
	var isForced = require_is_forced();
	var path = require_path();
	var bind = require_function_bind_context();
	var createNonEnumerableProperty = require_create_non_enumerable_property();
	var defineBuiltIn = require_define_built_in();
	var copyConstructorProperties = require_copy_constructor_properties();
	var hasOwn = require_has_own_property();
	var inheritIfRequired = require_inherit_if_required();
	require_shared_store();
	var wrapConstructor = function(NativeConstructor, arity, namespace) {
		var Wrapper = function(a, b, c) {
			var instance;
			if (this instanceof Wrapper) {
				switch (arguments.length) {
					case 0:
						instance = new NativeConstructor();
						break;
					case 1:
						instance = new NativeConstructor(a);
						break;
					case 2:
						instance = new NativeConstructor(a, b);
						break;
					default: instance = new NativeConstructor(a, b, c);
				}
				return inheritIfRequired(instance, this, Wrapper);
			}
			return apply(NativeConstructor, this, arguments);
		};
		Wrapper.prototype = NativeConstructor.prototype;
		try {
			defineBuiltIn(Wrapper, "length", arity === void 0 ? NativeConstructor.length : arity, { nonWritable: true });
		} catch (error) {}
		if (namespace) copyConstructorProperties(Wrapper, namespace);
		copyConstructorProperties(Wrapper, NativeConstructor);
		return Wrapper;
	};
	module.exports = function(options, source) {
		var TARGET = options.target;
		var GLOBAL = options.global;
		var STATIC = options.stat;
		var PROTO = options.proto;
		var nativeSource = GLOBAL ? globalThis : STATIC ? globalThis[TARGET] : globalThis[TARGET] && globalThis[TARGET].prototype;
		var target = GLOBAL ? path : path[TARGET] || createNonEnumerableProperty(path, TARGET, {})[TARGET];
		var targetPrototype = target.prototype;
		var FORCED, USE_NATIVE, VIRTUAL_PROTOTYPE;
		var key, sourceProperty, targetProperty, nativeProperty, resultProperty, descriptor;
		for (key in source) {
			FORCED = isForced(GLOBAL ? key : TARGET + (STATIC ? "." : "#") + key, options.forced);
			USE_NATIVE = !FORCED && nativeSource && hasOwn(nativeSource, key);
			targetProperty = target[key];
			if (nativeSource && (USE_NATIVE || options.constructor === true)) if (options.dontCallGetSet) {
				descriptor = getOwnPropertyDescriptor(nativeSource, key);
				nativeProperty = descriptor && descriptor.value;
			} else nativeProperty = nativeSource[key];
			if (!nativeProperty) USE_NATIVE = false;
			sourceProperty = USE_NATIVE ? nativeProperty : source[key];
			if (!FORCED && !PROTO && typeof targetProperty == typeof sourceProperty) continue;
			if (options.bind && USE_NATIVE) resultProperty = bind(sourceProperty, globalThis);
			else if (options.wrap && USE_NATIVE) resultProperty = wrapConstructor(sourceProperty, options.arity, targetProperty);
			else if (PROTO && isCallable(sourceProperty)) resultProperty = uncurryThis(sourceProperty);
			else resultProperty = sourceProperty;
			if (options.constructor === true && isCallable(resultProperty) && resultProperty !== nativeProperty) defineBuiltIn(resultProperty, "prototype", resultProperty.prototype, {
				nonWritable: true,
				nonConfigurable: true
			});
			if ((!USE_NATIVE || resultProperty !== nativeProperty) && (options.sham || sourceProperty && sourceProperty.sham || targetProperty && targetProperty.sham)) createNonEnumerableProperty(resultProperty, "sham", true);
			defineBuiltIn(target, key, resultProperty, options);
			if (PROTO) {
				VIRTUAL_PROTOTYPE = TARGET + "Prototype";
				if (!hasOwn(path, VIRTUAL_PROTOTYPE)) createNonEnumerableProperty(path, VIRTUAL_PROTOTYPE, {});
				createNonEnumerableProperty(path[VIRTUAL_PROTOTYPE], key, sourceProperty);
				if (options.real && targetPrototype && (FORCED || !targetPrototype[key])) createNonEnumerableProperty(targetPrototype, key, sourceProperty);
			}
		}
	};
}));
// node_modules/core-js-pure/internals/function-name.js
var require_function_name = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var hasOwn = require_has_own_property();
	var FunctionPrototype = Function.prototype;
	var getDescriptor = DESCRIPTORS && Object.getOwnPropertyDescriptor;
	var EXISTS = hasOwn(FunctionPrototype, "name");
	module.exports = {
		EXISTS,
		PROPER: EXISTS && function something() {}.name === "something",
		CONFIGURABLE: EXISTS && (!DESCRIPTORS || DESCRIPTORS && getDescriptor(FunctionPrototype, "name").configurable)
	};
}));
// node_modules/core-js-pure/internals/object-keys.js
var require_object_keys = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var internalObjectKeys = require_object_keys_internal();
	var enumBugKeys = require_enum_bug_keys();
	module.exports = DESCRIPTORS && Object.keys || function keys(O) {
		return internalObjectKeys(O, enumBugKeys);
	};
}));
// node_modules/core-js-pure/internals/object-define-properties.js
var require_object_define_properties = /* @__PURE__ */ __commonJSMin(((exports) => {
	var DESCRIPTORS = require_descriptors();
	var V8_PROTOTYPE_DEFINE_BUG = require_v8_prototype_define_bug();
	var definePropertyModule = require_object_define_property();
	var anObject = require_an_object();
	var toIndexedObject = require_to_indexed_object();
	var objectKeys = require_object_keys();
	exports.f = DESCRIPTORS && !V8_PROTOTYPE_DEFINE_BUG ? Object.defineProperties : function defineProperties(O, Properties) {
		anObject(O);
		var props = toIndexedObject(Properties);
		var keys = objectKeys(Properties);
		var length = keys.length;
		var index = 0;
		var key;
		while (length > index) definePropertyModule.f(O, key = keys[index++], props[key]);
		return O;
	};
}));
// node_modules/core-js-pure/internals/html.js
var require_html = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = require_get_built_in()("document", "documentElement");
}));
// node_modules/core-js-pure/internals/object-create.js
var require_object_create = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var anObject = require_an_object();
	var definePropertiesModule = require_object_define_properties();
	var enumBugKeys = require_enum_bug_keys();
	var hiddenKeys = require_hidden_keys();
	var html = require_html();
	var documentCreateElement = require_document_create_element();
	var sharedKey = require_shared_key();
	var GT = ">";
	var LT = "<";
	var PROTOTYPE = "prototype";
	var SCRIPT = "script";
	var IE_PROTO = sharedKey("IE_PROTO");
	var EmptyConstructor = function() {};
	var scriptTag = function(content) {
		return LT + SCRIPT + GT + content + LT + "/" + SCRIPT + GT;
	};
	var NullProtoObjectViaActiveX = function(activeXDocument) {
		activeXDocument.write(scriptTag(""));
		activeXDocument.close();
		var temp = activeXDocument.parentWindow.Object;
		activeXDocument = null;
		return temp;
	};
	var NullProtoObjectViaIFrame = function() {
		var iframe = documentCreateElement("iframe");
		var JS = "java" + SCRIPT + ":";
		var iframeDocument;
		iframe.style.display = "none";
		html.appendChild(iframe);
		iframe.src = String(JS);
		iframeDocument = iframe.contentWindow.document;
		iframeDocument.open();
		iframeDocument.write(scriptTag("document.F=Object"));
		iframeDocument.close();
		return iframeDocument.F;
	};
	var activeXDocument;
	var NullProtoObject = function() {
		try {
			activeXDocument = new ActiveXObject("htmlfile");
		} catch (error) {}
		NullProtoObject = typeof document == "undefined" || document.domain && activeXDocument ? NullProtoObjectViaActiveX(activeXDocument) : NullProtoObjectViaIFrame();
		var length = enumBugKeys.length;
		while (length--) delete NullProtoObject[PROTOTYPE][enumBugKeys[length]];
		return NullProtoObject();
	};
	hiddenKeys[IE_PROTO] = true;
	module.exports = Object.create || function create(O, Properties) {
		var result;
		if (O !== null) {
			EmptyConstructor[PROTOTYPE] = anObject(O);
			result = new EmptyConstructor();
			EmptyConstructor[PROTOTYPE] = null;
			result[IE_PROTO] = O;
		} else result = NullProtoObject();
		return Properties === void 0 ? result : definePropertiesModule.f(result, Properties);
	};
}));
// node_modules/core-js-pure/internals/correct-prototype-getter.js
var require_correct_prototype_getter = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = !require_fails()(function() {
		var F = function() {};
		F.prototype.constructor = null;
		return Object.getPrototypeOf(new F()) !== F.prototype;
	});
}));
// node_modules/core-js-pure/internals/object-get-prototype-of.js
var require_object_get_prototype_of = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var hasOwn = require_has_own_property();
	var isCallable = require_is_callable();
	var toObject = require_to_object();
	var sharedKey = require_shared_key();
	var CORRECT_PROTOTYPE_GETTER = require_correct_prototype_getter();
	var IE_PROTO = sharedKey("IE_PROTO");
	var $Object = Object;
	var ObjectPrototype = $Object.prototype;
	module.exports = CORRECT_PROTOTYPE_GETTER ? $Object.getPrototypeOf : function(O) {
		var object = toObject(O);
		if (hasOwn(object, IE_PROTO)) return object[IE_PROTO];
		var constructor = object.constructor;
		if (isCallable(constructor) && object instanceof constructor) return constructor.prototype;
		return object instanceof $Object ? ObjectPrototype : null;
	};
}));
// node_modules/core-js-pure/internals/iterators-core.js
var require_iterators_core = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var fails = require_fails();
	var isCallable = require_is_callable();
	var isObject = require_is_object();
	var create = require_object_create();
	var getPrototypeOf = require_object_get_prototype_of();
	var defineBuiltIn = require_define_built_in();
	var wellKnownSymbol = require_well_known_symbol();
	var IS_PURE = require_is_pure();
	var ITERATOR = wellKnownSymbol("iterator");
	var BUGGY_SAFARI_ITERATORS = false;
	var IteratorPrototype;
	var PrototypeOfArrayIteratorPrototype;
	var arrayIterator;
	if ([].keys) {
		arrayIterator = [].keys();
		if (!("next" in arrayIterator)) BUGGY_SAFARI_ITERATORS = true;
		else {
			PrototypeOfArrayIteratorPrototype = getPrototypeOf(getPrototypeOf(arrayIterator));
			if (PrototypeOfArrayIteratorPrototype !== Object.prototype) IteratorPrototype = PrototypeOfArrayIteratorPrototype;
		}
	}
	if (!isObject(IteratorPrototype) || fails(function() {
		var test = {};
		return IteratorPrototype[ITERATOR].call(test) !== test;
	})) IteratorPrototype = {};
	else if (IS_PURE) IteratorPrototype = create(IteratorPrototype);
	if (!isCallable(IteratorPrototype[ITERATOR])) defineBuiltIn(IteratorPrototype, ITERATOR, function() {
		return this;
	});
	module.exports = {
		IteratorPrototype,
		BUGGY_SAFARI_ITERATORS
	};
}));
// node_modules/core-js-pure/internals/make-built-in.js
var require_make_built_in = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = function(value) {
		return value;
	};
}));
// node_modules/core-js-pure/internals/to-string-tag-support.js
var require_to_string_tag_support = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var TO_STRING_TAG = require_well_known_symbol()("toStringTag");
	var test = {};
	test[TO_STRING_TAG] = "z";
	module.exports = String(test) === "[object z]";
}));
// node_modules/core-js-pure/internals/classof.js
var require_classof = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var TO_STRING_TAG_SUPPORT = require_to_string_tag_support();
	var isCallable = require_is_callable();
	var classofRaw = require_classof_raw();
	var TO_STRING_TAG = require_well_known_symbol()("toStringTag");
	var $Object = Object;
	var CORRECT_ARGUMENTS = classofRaw(function() {
		return arguments;
	}()) === "Arguments";
	var tryGet = function(it, key) {
		try {
			return it[key];
		} catch (error) {}
	};
	module.exports = TO_STRING_TAG_SUPPORT ? classofRaw : function(it) {
		var O, tag, result;
		return it === void 0 ? "Undefined" : it === null ? "Null" : typeof (tag = tryGet(O = $Object(it), TO_STRING_TAG)) == "string" ? tag : CORRECT_ARGUMENTS ? classofRaw(O) : (result = classofRaw(O)) === "Object" && isCallable(O.callee) ? "Arguments" : result;
	};
}));
// node_modules/core-js-pure/internals/object-to-string.js
var require_object_to_string = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var TO_STRING_TAG_SUPPORT = require_to_string_tag_support();
	var classof = require_classof();
	module.exports = TO_STRING_TAG_SUPPORT ? {}.toString : function toString() {
		return "[object " + classof(this) + "]";
	};
}));
// node_modules/core-js-pure/internals/set-to-string-tag.js
var require_set_to_string_tag = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var TO_STRING_TAG_SUPPORT = require_to_string_tag_support();
	var defineProperty = require_object_define_property().f;
	var createNonEnumerableProperty = require_create_non_enumerable_property();
	var hasOwn = require_has_own_property();
	var toString = require_object_to_string();
	var TO_STRING_TAG = require_well_known_symbol()("toStringTag");
	module.exports = function(it, TAG, STATIC, SET_METHOD) {
		var target = STATIC ? it : it && it.prototype;
		if (target) {
			if (!hasOwn(target, TO_STRING_TAG)) defineProperty(target, TO_STRING_TAG, {
				configurable: true,
				value: TAG
			});
			if (SET_METHOD && !TO_STRING_TAG_SUPPORT) createNonEnumerableProperty(target, "toString", toString);
		}
	};
}));
// node_modules/core-js-pure/internals/iterator-create-constructor.js
var require_iterator_create_constructor = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var IteratorPrototype = require_iterators_core().IteratorPrototype;
	var create = require_object_create();
	var createPropertyDescriptor = require_create_property_descriptor();
	var makeBuiltIn = require_make_built_in();
	var setToStringTag = require_set_to_string_tag();
	var Iterators = require_iterators();
	var returnThis = function() {
		return this;
	};
	module.exports = function(IteratorConstructor, NAME, next, ENUMERABLE_NEXT, TO_STRING_TAG) {
		TO_STRING_TAG = TO_STRING_TAG || NAME + " Iterator";
		IteratorConstructor.prototype = create(IteratorPrototype, { next: createPropertyDescriptor(+!ENUMERABLE_NEXT, makeBuiltIn(next, "next")) });
		setToStringTag(IteratorConstructor, TO_STRING_TAG, false, true);
		Iterators[TO_STRING_TAG] = returnThis;
		return IteratorConstructor;
	};
}));
// node_modules/core-js-pure/internals/iterator-define.js
var require_iterator_define = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var $ = require_export();
	var call = require_function_call();
	var IS_PURE = require_is_pure();
	var FunctionName = require_function_name();
	var isCallable = require_is_callable();
	var createIteratorConstructor = require_iterator_create_constructor();
	var getPrototypeOf = require_object_get_prototype_of();
	var setPrototypeOf = require_object_set_prototype_of();
	var setToStringTag = require_set_to_string_tag();
	var defineProperty = require_object_define_property().f;
	var defineBuiltIn = require_define_built_in();
	var wellKnownSymbol = require_well_known_symbol();
	var Iterators = require_iterators();
	var IteratorsCore = require_iterators_core();
	var PROPER_FUNCTION_NAME = FunctionName.PROPER;
	var CONFIGURABLE_FUNCTION_NAME = FunctionName.CONFIGURABLE;
	var IteratorPrototype = IteratorsCore.IteratorPrototype;
	var BUGGY_SAFARI_ITERATORS = IteratorsCore.BUGGY_SAFARI_ITERATORS;
	var ITERATOR = wellKnownSymbol("iterator");
	var KEYS = "keys";
	var VALUES = "values";
	var ENTRIES = "entries";
	var returnThis = function() {
		return this;
	};
	module.exports = function(Iterable, NAME, IteratorConstructor, next, DEFAULT, IS_SET, FORCED) {
		createIteratorConstructor(IteratorConstructor, NAME, next);
		var getIterationMethod = function(KIND) {
			if (KIND === DEFAULT && defaultIterator) return defaultIterator;
			if (!BUGGY_SAFARI_ITERATORS && KIND && KIND in IterablePrototype) return IterablePrototype[KIND];
			switch (KIND) {
				case KEYS: return function keys() {
					return new IteratorConstructor(this, KIND);
				};
				case VALUES: return function values() {
					return new IteratorConstructor(this, KIND);
				};
				case ENTRIES: return function entries() {
					return new IteratorConstructor(this, KIND);
				};
			}
			return function() {
				return new IteratorConstructor(this);
			};
		};
		var TO_STRING_TAG = NAME + " Iterator";
		var INCORRECT_VALUES_NAME = false;
		var IterablePrototype = Iterable.prototype;
		var nativeIterator = IterablePrototype[ITERATOR] || IterablePrototype["@@iterator"] || DEFAULT && IterablePrototype[DEFAULT];
		var defaultIterator = !BUGGY_SAFARI_ITERATORS && nativeIterator || getIterationMethod(DEFAULT);
		var anyNativeIterator = NAME === "Array" ? IterablePrototype.entries || nativeIterator : nativeIterator;
		var CurrentIteratorPrototype, methods, KEY;
		if (anyNativeIterator) {
			CurrentIteratorPrototype = getPrototypeOf(anyNativeIterator.call(new Iterable()));
			if (CurrentIteratorPrototype !== Object.prototype && CurrentIteratorPrototype.next) {
				if (!IS_PURE && getPrototypeOf(CurrentIteratorPrototype) !== IteratorPrototype) {
					if (setPrototypeOf) setPrototypeOf(CurrentIteratorPrototype, IteratorPrototype);
					else if (!isCallable(CurrentIteratorPrototype[ITERATOR])) defineBuiltIn(CurrentIteratorPrototype, ITERATOR, returnThis);
				}
				setToStringTag(CurrentIteratorPrototype, TO_STRING_TAG, true, true);
				if (IS_PURE) Iterators[TO_STRING_TAG] = returnThis;
			}
		}
		if (PROPER_FUNCTION_NAME && DEFAULT === VALUES && nativeIterator && nativeIterator.name !== VALUES) {
			if (!IS_PURE && CONFIGURABLE_FUNCTION_NAME) try {
				defineProperty(nativeIterator, "name", { value: VALUES });
			} catch (error) {}
			if (IS_PURE || nativeIterator.name !== VALUES) {
				INCORRECT_VALUES_NAME = true;
				defaultIterator = function values() {
					return call(nativeIterator, this);
				};
			}
		}
		if (DEFAULT) {
			methods = {
				values: getIterationMethod(VALUES),
				keys: IS_SET ? defaultIterator : getIterationMethod(KEYS),
				entries: getIterationMethod(ENTRIES)
			};
			if (FORCED) {
				for (KEY in methods) if (BUGGY_SAFARI_ITERATORS || INCORRECT_VALUES_NAME || !(KEY in IterablePrototype)) defineBuiltIn(IterablePrototype, KEY, methods[KEY]);
			} else $({
				target: NAME,
				proto: true,
				forced: BUGGY_SAFARI_ITERATORS || INCORRECT_VALUES_NAME
			}, methods);
		}
		if ((!IS_PURE || FORCED) && IterablePrototype[ITERATOR] !== defaultIterator) defineBuiltIn(IterablePrototype, ITERATOR, defaultIterator, { name: DEFAULT });
		Iterators[NAME] = defaultIterator;
		return methods;
	};
}));
// node_modules/core-js-pure/internals/create-iter-result-object.js
var require_create_iter_result_object = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = function(value, done) {
		return {
			value,
			done
		};
	};
}));
// node_modules/core-js-pure/modules/es.array.iterator.js
var require_es_array_iterator = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var toIndexedObject = require_to_indexed_object();
	var lengthOfArrayLike = require_length_of_array_like();
	var addToUnscopables = require_add_to_unscopables();
	var Iterators = require_iterators();
	var InternalStateModule = require_internal_state();
	var defineProperty = require_object_define_property().f;
	var defineIterator = require_iterator_define();
	var createIterResultObject = require_create_iter_result_object();
	var IS_PURE = require_is_pure();
	var DESCRIPTORS = require_descriptors();
	var ARRAY_ITERATOR = "Array Iterator";
	var setInternalState = InternalStateModule.set;
	var getInternalState = InternalStateModule.getterFor(ARRAY_ITERATOR);
	module.exports = defineIterator(Array, "Array", function(iterated, kind) {
		setInternalState(this, {
			type: ARRAY_ITERATOR,
			target: toIndexedObject(iterated),
			index: 0,
			kind
		});
	}, function next() {
		var state = getInternalState(this);
		var target = state.target;
		var index = state.index;
		if (!target || index >= lengthOfArrayLike(target)) {
			state.target = null;
			return createIterResultObject(void 0, true);
		}
		state.index = index + 1;
		switch (state.kind) {
			case "keys": return createIterResultObject(index, false);
			case "values": return createIterResultObject(target[index], false);
		}
		return createIterResultObject([index, target[index]], false);
	}, "values");
	var values = Iterators.Array;
	addToUnscopables("keys");
	addToUnscopables("values");
	addToUnscopables("entries");
	if (!IS_PURE && DESCRIPTORS && values.name !== "values") try {
		defineProperty(values, "name", { value: "values" });
	} catch (error) {}
}));
// node_modules/core-js-pure/modules/es.reflect.own-keys.js
var require_es_reflect_own_keys = /* @__PURE__ */ __commonJSMin((() => {
	require_export()({
		target: "Reflect",
		stat: true
	}, { ownKeys: require_own_keys() });
}));
// node_modules/core-js-pure/internals/url-constructor-detection.js
var require_url_constructor_detection = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var getBuiltIn = require_get_built_in();
	var fails = require_fails();
	var wellKnownSymbol = require_well_known_symbol();
	var DESCRIPTORS = require_descriptors();
	var ENVIRONMENT = require_environment();
	var IS_PURE = require_is_pure();
	var denoVersion = getBuiltIn("Deno", "version");
	var ITERATOR = wellKnownSymbol("iterator");
	var accepts = function(input) {
		try {
			return !!new URL(input);
		} catch (error) {}
	};
	module.exports = !fails(function() {
		if (denoVersion && /^1\.(?:2[5-9]|3\d|4[0-3])\./.test(denoVersion.deno)) return true;
		var url = new URL("b?a=1&b=2&c=3", "https://a");
		var params = url.searchParams;
		var params2 = new URLSearchParams("a=1&a=2&b=3");
		var result = "";
		url.pathname = "c%20d";
		params.forEach(function(value, key) {
			params["delete"]("b");
			result += key + value;
		});
		params2["delete"]("a", 2);
		params2["delete"]("b", void 0);
		return IS_PURE && (!url.toJSON || !params2.has("a", 1) || params2.has("a", 2) || !params2.has("a", void 0) || params2.has("b")) || !params.size && (IS_PURE || !DESCRIPTORS) || !params.sort || url.href !== "https://a/c%20d?a=1&c=3" || params.get("c") !== "3" || String(new URLSearchParams("?a=1")) !== "a=1" || !params[ITERATOR] || new URL("https://a@b").username !== "a" || new URLSearchParams(new URLSearchParams("a=b")).get("a") !== "b" || new URL("https://тест").host !== "xn--e1aybc" || new URL("https://a#б").hash !== "#%D0%B1" || result !== "a1c3" || new URL("https://x", void 0).host !== "x" || accepts("http://ab") || accepts("http://foo.09") || new URL("i", "sc://ho/pa").host !== "ho" || accepts("sc://a<b") || new URL("http://127.0.0.%31").host !== "127.0.0.1" || ENVIRONMENT === "BUN" && new URL("blob:https://a/b").origin !== "https://a" || String(new URLSearchParams({ constructor: 1 })) !== "constructor=1";
	});
}));
// node_modules/core-js-pure/internals/url-search-params-body.js
var require_url_search_params_body = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = function() {};
}));
// node_modules/core-js-pure/modules/es.string.from-code-point.js
var require_es_string_from_code_point = /* @__PURE__ */ __commonJSMin((() => {
	var $ = require_export();
	var fails = require_fails();
	var uncurryThis = require_function_uncurry_this();
	var toAbsoluteIndex = require_to_absolute_index();
	var $RangeError = RangeError;
	var fromCharCode = String.fromCharCode;
	var $fromCodePoint = String.fromCodePoint;
	var join = uncurryThis([].join);
	$({
		target: "String",
		stat: true,
		arity: 1,
		forced: fails(function() {
			var counter = 0;
			$fromCodePoint({ valueOf: function() {
				return counter++;
			} });
			return counter !== 1 || $fromCodePoint.length !== 1;
		})
	}, { fromCodePoint: function fromCodePoint(x) {
		var elements = [];
		var length = arguments.length;
		var i = 0;
		var code;
		while (length > i) {
			code = +arguments[i];
			if (toAbsoluteIndex(code, 1114111) !== code) throw new $RangeError(code + " is not a valid code point");
			elements[i++] = code < 65536 ? fromCharCode(code) : fromCharCode(((code -= 65536) >> 10) + 55296, code % 1024 + 56320);
		}
		return join(elements, "");
	} });
}));
// node_modules/core-js-pure/internals/to-string.js
var require_to_string = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var fails = require_fails();
	var isObject = require_is_object();
	var isSymbol = require_is_symbol();
	var toPrimitive = require_to_primitive();
	var USE_SYMBOL_AS_UID = require_use_symbol_as_uid();
	var $Object = Object;
	var $String = String;
	var $TypeError = TypeError;
	var BROKEN_BOXED_SYMBOL = USE_SYMBOL_AS_UID && !fails(function() {
		$String($Object(Symbol("toString detection")));
	});
	module.exports = function(argument) {
		if (typeof argument == "string") return argument;
		if (BROKEN_BOXED_SYMBOL && isObject(argument)) argument = toPrimitive(argument, "string");
		if (isSymbol(argument)) throw new $TypeError("Cannot convert a Symbol value to a string");
		return $String(argument);
	};
}));
// node_modules/core-js-pure/modules/es.string.to-well-formed.js
var require_es_string_to_well_formed = /* @__PURE__ */ __commonJSMin((() => {
	var $ = require_export();
	var call = require_function_call();
	var uncurryThis = require_function_uncurry_this();
	var requireObjectCoercible = require_require_object_coercible();
	var toString = require_to_string();
	var fails = require_fails();
	var charCodeAt = uncurryThis("".charCodeAt);
	var stringSlice = uncurryThis("".slice);
	var $toWellFormed = "".toWellFormed;
	var REPLACEMENT_CHARACTER = "�";
	var TO_STRING_CONVERSION_BUG = $toWellFormed && fails(function() {
		return call($toWellFormed, 1) !== "1";
	});
	$({
		target: "String",
		proto: true,
		forced: TO_STRING_CONVERSION_BUG
	}, { toWellFormed: function toWellFormed() {
		var S = toString(requireObjectCoercible(this));
		if (TO_STRING_CONVERSION_BUG) return call($toWellFormed, S);
		var length = S.length;
		var result = "";
		var start = 0;
		for (var i = 0; i < length; i++) {
			var charCode = charCodeAt(S, i);
			if ((charCode & 63488) !== 55296) continue;
			if (charCode < 56320 && i + 1 < length && (charCodeAt(S, i + 1) & 64512) === 56320) i++;
			else {
				result += stringSlice(S, start, i) + REPLACEMENT_CHARACTER;
				start = i + 1;
			}
		}
		return start ? result + stringSlice(S, start) : S;
	} });
}));
// node_modules/core-js-pure/internals/get-built-in-prototype-method.js
var require_get_built_in_prototype_method = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var globalThis = require_global_this();
	var path = require_path();
	module.exports = function(CONSTRUCTOR, METHOD) {
		var Namespace = path[CONSTRUCTOR + "Prototype"];
		var pureMethod = Namespace && Namespace[METHOD];
		if (pureMethod) return pureMethod;
		var NativeConstructor = globalThis[CONSTRUCTOR];
		var NativePrototype = NativeConstructor && NativeConstructor.prototype;
		return NativePrototype && NativePrototype[METHOD];
	};
}));
// node_modules/core-js-pure/internals/to-usv-string.js
var require_to_usv_string = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	require_es_string_to_well_formed();
	var uncurryThis = require_function_uncurry_this();
	var getBuiltInPrototypeMethod = require_get_built_in_prototype_method();
	var toString = require_to_string();
	var toWellFormed = uncurryThis(getBuiltInPrototypeMethod("String", "toWellFormed"));
	module.exports = function(argument) {
		return toWellFormed(toString(argument));
	};
}));
// node_modules/core-js-pure/internals/url-percent-coding.js
var require_url_percent_coding = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	require_es_string_from_code_point();
	var getBuiltIn = require_get_built_in();
	var uncurryThis = require_function_uncurry_this();
	var toUSVString = require_to_usv_string();
	var fromCharCode = String.fromCharCode;
	var fromCodePoint = getBuiltIn("String", "fromCodePoint");
	var $encodeURIComponent = encodeURIComponent;
	var $parseInt = parseInt;
	var charAt = uncurryThis("".charAt);
	var stringSlice = uncurryThis("".slice);
	var exec = uncurryThis(/./.exec);
	var FALLBACK_REPLACER = "�";
	var VALID_HEX = /^[0-9a-f]+$/i;
	var parseHexOctet = function(string, start) {
		var substr = stringSlice(string, start, start + 2);
		if (!exec(VALID_HEX, substr)) return NaN;
		return $parseInt(substr, 16);
	};
	var decode = function(input) {
		var length = input.length;
		var result = "";
		var i = 0;
		while (i < length) {
			var decodedChar = charAt(input, i);
			if (decodedChar === "%") {
				if (charAt(input, i + 1) === "%" || i + 3 > length) {
					result += "%";
					i++;
					continue;
				}
				var octet = parseHexOctet(input, i + 1);
				if (octet !== octet) {
					result += decodedChar;
					i++;
					continue;
				}
				i += 2;
				if (octet < 128) decodedChar = fromCharCode(octet);
				else {
					if (octet < 194 || octet > 244) {
						result += FALLBACK_REPLACER;
						i++;
						continue;
					}
					var byteSequenceLength = octet < 224 ? 2 : octet < 240 ? 3 : 4;
					var codePoint = octet & 127 >> byteSequenceLength;
					var sequenceIndex = 1;
					while (sequenceIndex < byteSequenceLength) {
						i++;
						if (i + 3 > length || charAt(input, i) !== "%") break;
						var nextByte = parseHexOctet(input, i + 1);
						if (nextByte !== nextByte || nextByte > 191 || nextByte < 128) break;
						if (sequenceIndex === 1) {
							if (octet === 224 && nextByte < 160) break;
							if (octet === 237 && nextByte > 159) break;
							if (octet === 240 && nextByte < 144) break;
							if (octet === 244 && nextByte > 143) break;
						}
						codePoint = codePoint << 6 | nextByte & 63;
						i += 2;
						sequenceIndex++;
					}
					if (sequenceIndex !== byteSequenceLength) {
						result += FALLBACK_REPLACER;
						continue;
					}
					decodedChar = fromCodePoint(codePoint);
				}
			}
			result += decodedChar;
			i++;
		}
		return result;
	};
	var encode = function(input) {
		try {
			return $encodeURIComponent(input);
		} catch (error) {
			return $encodeURIComponent(toUSVString(input));
		}
	};
	module.exports = {
		decode,
		encode
	};
}));
// node_modules/core-js-pure/internals/define-built-in-accessor.js
var require_define_built_in_accessor = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var defineProperty = require_object_define_property();
	module.exports = function(target, name, descriptor) {
		return defineProperty.f(target, name, descriptor);
	};
}));
// node_modules/core-js-pure/internals/define-built-ins.js
var require_define_built_ins = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var defineBuiltIn = require_define_built_in();
	module.exports = function(target, src, options) {
		for (var key in src) if (options && options.unsafe && target[key]) target[key] = src[key];
		else defineBuiltIn(target, key, src[key], options);
		return target;
	};
}));
// node_modules/core-js-pure/internals/an-instance.js
var require_an_instance = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var isPrototypeOf = require_object_is_prototype_of();
	var $TypeError = TypeError;
	module.exports = function(it, Prototype) {
		if (isPrototypeOf(Prototype, it)) return it;
		throw new $TypeError("Incorrect invocation");
	};
}));
// node_modules/core-js-pure/internals/get-internal-iterator.js
var require_get_internal_iterator = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var classof = require_classof();
	var hasOwn = require_has_own_property();
	var Iterators = require_iterators();
	module.exports = function(it) {
		var klass = classof(it);
		if (klass === "Arguments") klass = "Array";
		return hasOwn(Iterators, klass) ? Iterators[klass] : void 0;
	};
}));
// node_modules/core-js-pure/internals/get-iterator-method-internal.js
var require_get_iterator_method_internal = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var getMethod = require_get_method();
	var isNullOrUndefined = require_is_null_or_undefined();
	var getInternalIterator = require_get_internal_iterator();
	var wellKnownSymbol = require_well_known_symbol();
	var USE_SYMBOL_AS_UID = require_use_symbol_as_uid();
	var ITERATOR = wellKnownSymbol("iterator");
	module.exports = function(it) {
		if (!isNullOrUndefined(it)) {
			var method = getMethod(it, ITERATOR);
			if (method !== void 0) return method;
			if (!USE_SYMBOL_AS_UID) method = getMethod(it, "@@iterator");
			return method !== void 0 ? method : getInternalIterator(it);
		}
	};
}));
// node_modules/core-js-pure/internals/get-iterator-internal.js
var require_get_iterator_internal = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var call = require_function_call();
	var isCallable = require_is_callable();
	var anObject = require_an_object();
	var tryToString = require_try_to_string();
	var getIteratorMethod = require_get_iterator_method_internal();
	var $TypeError = TypeError;
	module.exports = function(argument, usingIterator) {
		var iteratorMethod = arguments.length < 2 ? getIteratorMethod(argument) : usingIterator;
		if (isCallable(iteratorMethod)) return anObject(call(iteratorMethod, argument));
		throw new $TypeError(tryToString(argument) + " is not iterable");
	};
}));
// node_modules/core-js-pure/internals/validate-arguments-length.js
var require_validate_arguments_length = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var $TypeError = TypeError;
	module.exports = function(passed, required) {
		if (passed < required) throw new $TypeError("Not enough arguments");
		return passed;
	};
}));
// node_modules/core-js-pure/internals/array-slice-simple.js
var require_array_slice_simple = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var createPropertyDescriptor = require_create_property_descriptor();
	var $Array = Array;
	var defineProperty = Object.defineProperty;
	module.exports = function(list, start, end) {
		var k = start || 0;
		var fin = end === void 0 ? list.length : end;
		var result = new $Array(fin > k ? fin - k : 0);
		for (var n = 0; k < fin; k++, n++) {
			var value = list[k];
			if (DESCRIPTORS && n in result) defineProperty(result, n, createPropertyDescriptor(0, value));
			else result[n] = value;
		}
		return result;
	};
}));
// node_modules/core-js-pure/internals/array-sort.js
var require_array_sort = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var arraySlice = require_array_slice_simple();
	var floor = Math.floor;
	var sortRange = function(array, comparefn, buffer, start, end) {
		var length = end - start;
		var i, j, element, middle;
		if (length < 8) for (i = start + 1; i < end; i++) {
			element = array[i];
			j = i;
			while (j > start && comparefn(array[j - 1], element) > 0) {
				array[j] = array[j - 1];
				j--;
			}
			if (j !== i) array[j] = element;
		}
		else {
			length = floor(length / 2);
			middle = start + length;
			sortRange(array, comparefn, buffer, start, middle);
			sortRange(array, comparefn, buffer, middle, end);
			for (i = 0; i < length; i++) buffer[i] = array[start + i];
			i = 0;
			j = middle;
			while (i < length) {
				if (j === end || comparefn(buffer[i], array[j]) <= 0) {
					array[start] = buffer[i];
					i++;
				} else {
					array[start] = array[j];
					j++;
				}
				start++;
			}
		}
	};
	module.exports = function(array, comparefn) {
		var length = array.length;
		sortRange(array, comparefn, length < 8 ? void 0 : arraySlice(array, 0, floor(length / 2)), 0, length);
		return array;
	};
}));
// node_modules/core-js-pure/modules/web.url-search-params.constructor.js
var require_web_url_search_params_constructor = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	require_es_array_iterator();
	require_es_reflect_own_keys();
	var $ = require_export();
	var globalThis = require_global_this();
	var getBuiltIn = require_get_built_in();
	var call = require_function_call();
	var uncurryThis = require_function_uncurry_this();
	var uncurryThisAccessor = require_function_uncurry_this_accessor();
	var DESCRIPTORS = require_descriptors();
	var fails = require_fails();
	var USE_NATIVE_URL = require_url_constructor_detection();
	var patchBody = require_url_search_params_body();
	var percentCoding = require_url_percent_coding();
	var defineBuiltIn = require_define_built_in();
	var defineBuiltInAccessor = require_define_built_in_accessor();
	var defineBuiltIns = require_define_built_ins();
	var setToStringTag = require_set_to_string_tag();
	var createIteratorConstructor = require_iterator_create_constructor();
	var InternalStateModule = require_internal_state();
	var anInstance = require_an_instance();
	var hasOwn = require_has_own_property();
	var propertyIsEnumerableModule = require_object_property_is_enumerable();
	var bind = require_function_bind_context();
	var anObject = require_an_object();
	var isObject = require_is_object();
	var toUSVString = require_to_usv_string();
	var create = require_object_create();
	var getPrototypeOf = require_object_get_prototype_of();
	var setPrototypeOf = require_object_set_prototype_of();
	var getIterator = require_get_iterator_internal();
	var getIteratorMethod = require_get_iterator_method_internal();
	var createIterResultObject = require_create_iter_result_object();
	var validateArgumentsLength = require_validate_arguments_length();
	var wellKnownSymbol = require_well_known_symbol();
	var arraySort = require_array_sort();
	var ITERATOR = wellKnownSymbol("iterator");
	var URL_SEARCH_PARAMS = "URLSearchParams";
	var URL_SEARCH_PARAMS_ITERATOR = URL_SEARCH_PARAMS + "Iterator";
	var setInternalState = InternalStateModule.set;
	var hasInternalState = InternalStateModule.has;
	var getInternalParamsState = InternalStateModule.getterFor(URL_SEARCH_PARAMS);
	var getInternalIteratorState = InternalStateModule.getterFor(URL_SEARCH_PARAMS_ITERATOR);
	var percentDecode = percentCoding.decode;
	var percentEncode = percentCoding.encode;
	var ownKeys = getBuiltIn("Reflect", "ownKeys");
	var TypeError = globalThis.TypeError;
	var NativeURL = globalThis.URL;
	var NativeURLSearchParams = globalThis.URLSearchParams;
	var NativeURLSearchParamsPrototype = NativeURLSearchParams && NativeURLSearchParams.prototype;
	var charAt = uncurryThis("".charAt);
	var exec = uncurryThis(/./.exec);
	var indexOf = uncurryThis("".indexOf);
	var join = uncurryThis([].join);
	var push = uncurryThis([].push);
	var replace = uncurryThis("".replace);
	var shift = uncurryThis([].shift);
	var split = uncurryThis("".split);
	var stringSlice = uncurryThis("".slice);
	var nativeAppend;
	var nativeDelete;
	var nativeSet;
	var nativeSort;
	var NATIVE_DELETE_BY_VALUE;
	var NATIVE_CARRIER = !!setPrototypeOf && !fails(function() {
		var params = new NativeURLSearchParams();
		nativeAppend = uncurryThis(NativeURLSearchParamsPrototype.append);
		nativeDelete = uncurryThis(NativeURLSearchParamsPrototype["delete"]);
		nativeSet = uncurryThis(NativeURLSearchParamsPrototype.set);
		nativeAppend(params, "a", "1");
		nativeAppend(params, "b", " +");
		nativeAppend(params, "a", "2");
		nativeSet(params, "a", "3");
		if (hasInternalState(params) || String(params) !== "a=3&b=+%2B") return true;
		nativeAppend(params, "b", "4");
		nativeDelete(params, "b", "4");
		NATIVE_DELETE_BY_VALUE = String(params) === "a=3&b=+%2B";
		if (NativeURLSearchParamsPrototype.sort) nativeSort = uncurryThis(NativeURLSearchParamsPrototype.sort);
	});
	var NATIVE_URL = "http://a";
	var nativeGetSearchParams;
	var nativeSetSearch;
	var stringifyBrokenCarrier;
	var NATIVE_URL_CARRIER = NATIVE_CARRIER && !fails(function() {
		var url = new NativeURL(NATIVE_URL);
		nativeGetSearchParams = uncurryThisAccessor(NativeURL.prototype, "searchParams", "get");
		nativeSetSearch = uncurryThisAccessor(NativeURL.prototype, "search", "set");
		var params = nativeGetSearchParams(url);
		nativeSetSearch(url, "b=1&a=+%2B");
		if (hasInternalState(params) || String(params) !== "b=1&a=+%2B") return true;
		if (!USE_NATIVE_URL) {
			nativeSetSearch(url, "c=%EF%BF%BF");
			if (String(params) !== "c=%EF%BF%BF") stringifyBrokenCarrier = uncurryThis(NativeURLSearchParamsPrototype.toString);
		}
		nativeSetSearch(url, "");
		return String(params) !== "";
	});
	var plus = /\+/g;
	var encodedNoncharacter = /%EF%B7%[9A][0-9A-F]|(?:%EF|%F[0-4]%[89AB]F)%BF%B[EF]/;
	var decodeQueryComponent = function(input) {
		return percentDecode(replace(input, plus, " "));
	};
	var find = /[!'()~]|%20/g;
	var replacements = {
		"!": "%21",
		"'": "%27",
		"(": "%28",
		")": "%29",
		"~": "%7E",
		"%20": "+"
	};
	var replacer = function(match) {
		return replacements[match];
	};
	var serialize = function(it) {
		return replace(percentEncode(it), find, replacer);
	};
	var URLSearchParamsIterator = createIteratorConstructor(function Iterator(params, kind) {
		setInternalState(this, {
			type: URL_SEARCH_PARAMS_ITERATOR,
			target: getInternalParamsState(params).entries,
			index: 0,
			kind
		});
	}, URL_SEARCH_PARAMS, function next() {
		var state = getInternalIteratorState(this);
		var target = state.target;
		var index = state.index;
		if (index >= target.length) return createIterResultObject(void 0, true);
		state.index++;
		var entry = target[index];
		switch (state.kind) {
			case "keys": return createIterResultObject(entry.key, false);
			case "values": return createIterResultObject(entry.value, false);
		}
		return createIterResultObject([entry.key, entry.value], false);
	}, true);
	var URLSearchParamsState = function(init) {
		this.entries = [];
		this.url = null;
		if (init !== void 0) {
			if (isObject(init)) this.parseObject(init);
			else {
				var query = toUSVString(init);
				this.parseQuery(charAt(query, 0) === "?" ? stringSlice(query, 1) : query);
			}
		}
	};
	URLSearchParamsState.prototype = {
		type: URL_SEARCH_PARAMS,
		bindURL: function(url) {
			this.url = url;
			this.update();
		},
		getFacade: function() {
			var that = this.facade;
			if (!that) {
				that = NATIVE_URL_CARRIER ? setPrototypeOf(nativeGetSearchParams(this.carrier = new NativeURL(NATIVE_URL)), URLSearchParamsPrototype) : create(URLSearchParamsPrototype);
				setInternalState(that, this);
				this.fill();
				if (!DESCRIPTORS) that.size = this.entries.length;
			}
			return that;
		},
		parseObject: function(object) {
			var entries = this.entries;
			var iteratorMethod = getIteratorMethod(object);
			var index = 0;
			var iterator, next, step, entryIterator, entryNext, pair;
			if (iteratorMethod !== void 0) {
				var sequence = [];
				iterator = getIterator(object, iteratorMethod);
				next = iterator.next;
				while (!(step = anObject(call(next, iterator))).done) {
					pair = [];
					entryIterator = getIterator(anObject(step.value));
					entryNext = entryIterator.next;
					while (!(step = anObject(call(entryNext, entryIterator))).done) push(pair, toUSVString(step.value));
					push(sequence, pair);
				}
				while (index < sequence.length) {
					pair = sequence[index++];
					if (pair.length !== 2) throw new TypeError("Expected sequence with length 2");
					push(entries, {
						key: pair[0],
						value: pair[1]
					});
				}
			} else {
				var keys = ownKeys(object);
				var record = create(null);
				var key, value, stringKey, recordKey;
				while (keys.length > index) {
					key = keys[index++];
					if (call(propertyIsEnumerableModule.f, object, key)) {
						stringKey = toUSVString(key);
						value = toUSVString(object[key]);
						recordKey = "$" + stringKey;
						if (hasOwn(record, recordKey)) record[recordKey].value = value;
						else push(entries, record[recordKey] = {
							key: stringKey,
							value
						});
					}
				}
			}
		},
		parseQuery: function(query) {
			if (query) {
				var entries = this.entries;
				var attributes = split(query, "&");
				var index = 0;
				var attribute, entry;
				while (index < attributes.length) {
					attribute = attributes[index++];
					if (attribute.length) {
						entry = split(attribute, "=");
						push(entries, {
							key: decodeQueryComponent(shift(entry)),
							value: decodeQueryComponent(join(entry, "="))
						});
					}
				}
			}
		},
		serialize: function() {
			var entries = this.entries;
			var result = [];
			var index = 0;
			var entry;
			while (index < entries.length) {
				entry = entries[index++];
				push(result, serialize(entry.key) + "=" + serialize(entry.value));
			}
			return join(result, "&");
		},
		update: function() {
			this.entries.length = 0;
			this.parseQuery(this.url.query);
			if (!DESCRIPTORS && this.facade) this.facade.size = this.entries.length;
			this.fill();
		},
		commit: function(method, key, value) {
			if (this.listed || this.carrier && stringifyBrokenCarrier && method) {
				if (method === nativeDelete && value === void 0) method(this.facade, key);
				else if (method) method(this.facade, key, value);
				else {
					if (key !== void 0) nativeDelete(this.facade, key);
					this.clear();
					this.fill();
				}
			}
			this.updateURL();
		},
		updateURL: function() {
			if (this.url) {
				this.url.update();
				if (this.carrier) {
					var query = this.url.query || "";
					if (!stringifyBrokenCarrier || stringifyBrokenCarrier(this.facade) !== query) this.fill(query);
				}
			}
		},
		clear: function() {
			var entries = this.entries;
			var index = 0;
			while (index < entries.length) nativeDelete(this.facade, entries[index++].key);
		},
		fill: function(query) {
			var entries = this.entries;
			var index = 0;
			var entry, i;
			if (this.carrier) {
				if (query === void 0) query = this.serialize();
				if (!stringifyBrokenCarrier || !exec(encodedNoncharacter, query)) return nativeSetSearch(this.carrier, query);
				var fields = split(query, "&");
				var repeated = create(null);
				var fixes = [];
				for (i = 0; i < entries.length; i++) {
					var key = entries[i].key;
					repeated[key] = hasOwn(repeated, key);
				}
				for (; index < entries.length; index++) {
					var match = exec(encodedNoncharacter, fields[index]);
					if (!match) continue;
					entry = entries[index];
					if (match.index < indexOf(fields[index], "=") || repeated[entry.key]) break;
					push(fixes, entry);
				}
				fields.length = index;
				nativeSetSearch(this.carrier, index === entries.length ? query : join(fields, "&"));
				for (i = 0; i < fixes.length; i++) {
					entry = fixes[i];
					nativeSet(this.facade, entry.key, entry.value);
				}
			} else if (!this.listed) return;
			while (index < entries.length) {
				entry = entries[index++];
				nativeAppend(this.facade, entry.key, entry.value);
			}
		}
	};
	var URLSearchParamsConstructor = function URLSearchParams() {
		var that = anInstance(this, URLSearchParamsPrototype);
		var state = new URLSearchParamsState(arguments.length > 0 ? arguments[0] : void 0);
		if (NATIVE_CARRIER) that = setPrototypeOf(new NativeURLSearchParams(), getPrototypeOf(that));
		setInternalState(that, state);
		state.listed = NATIVE_CARRIER;
		state.fill();
		if (!DESCRIPTORS) that.size = state.entries.length;
		return that;
	};
	var URLSearchParamsPrototype = URLSearchParamsConstructor.prototype;
	if (NATIVE_CARRIER) setPrototypeOf(URLSearchParamsPrototype, NativeURLSearchParamsPrototype);
	defineBuiltIns(URLSearchParamsPrototype, {
		append: function append(name, value) {
			var state = getInternalParamsState(this);
			validateArgumentsLength(arguments.length, 2);
			var key = toUSVString(name);
			var val = toUSVString(value);
			push(state.entries, {
				key,
				value: val
			});
			if (!DESCRIPTORS) this.size = state.entries.length;
			state.commit(nativeAppend, key, val);
		},
		"delete": function(name) {
			var state = getInternalParamsState(this);
			var length = validateArgumentsLength(arguments.length, 1);
			var entries = state.entries;
			var key = toUSVString(name);
			var $value = length < 2 ? void 0 : arguments[1];
			var value = $value === void 0 ? $value : toUSVString($value);
			var index = 0;
			var writeIndex = 0;
			var remains = false;
			while (index < entries.length) {
				var entry = entries[index++];
				if (entry.key !== key || value !== void 0 && entry.value !== value) {
					entries[writeIndex++] = entry;
					if (entry.key === key) remains = true;
				}
			}
			var changed = writeIndex < entries.length;
			entries.length = writeIndex;
			if (!DESCRIPTORS) this.size = entries.length;
			if (!changed) state.updateURL();
			else state.commit(!remains || NATIVE_DELETE_BY_VALUE ? nativeDelete : void 0, key, remains ? value : void 0);
		},
		get: function get(name) {
			var entries = getInternalParamsState(this).entries;
			validateArgumentsLength(arguments.length, 1);
			var key = toUSVString(name);
			var index = 0;
			for (; index < entries.length; index++) if (entries[index].key === key) return entries[index].value;
			return null;
		},
		getAll: function getAll(name) {
			var entries = getInternalParamsState(this).entries;
			validateArgumentsLength(arguments.length, 1);
			var key = toUSVString(name);
			var result = [];
			var index = 0;
			for (; index < entries.length; index++) if (entries[index].key === key) push(result, entries[index].value);
			return result;
		},
		has: function has(name) {
			var entries = getInternalParamsState(this).entries;
			var length = validateArgumentsLength(arguments.length, 1);
			var key = toUSVString(name);
			var $value = length < 2 ? void 0 : arguments[1];
			var value = $value === void 0 ? $value : toUSVString($value);
			var index = 0;
			while (index < entries.length) {
				var entry = entries[index++];
				if (entry.key === key && (value === void 0 || entry.value === value)) return true;
			}
			return false;
		},
		set: function set(name, value) {
			var state = getInternalParamsState(this);
			validateArgumentsLength(arguments.length, 2);
			var entries = state.entries;
			var found = false;
			var key = toUSVString(name);
			var val = toUSVString(value);
			var index = 0;
			var writeIndex = 0;
			var entry;
			for (; index < entries.length; index++) {
				entry = entries[index];
				if (entry.key === key) {
					if (found) continue;
					found = true;
					entry.value = val;
				}
				entries[writeIndex++] = entry;
			}
			entries.length = writeIndex;
			if (!found) push(entries, {
				key,
				value: val
			});
			if (!DESCRIPTORS) this.size = entries.length;
			state.commit(nativeSet, key, val);
		},
		sort: function sort() {
			var state = getInternalParamsState(this);
			var entries = state.entries;
			var index = 1;
			while (index < entries.length && entries[index - 1].key <= entries[index].key) index++;
			if (index >= entries.length) return state.updateURL();
			arraySort(entries, function(a, b) {
				return a.key > b.key ? 1 : -1;
			});
			state.commit(nativeSort);
		},
		forEach: function forEach(callback) {
			var entries = getInternalParamsState(this).entries;
			var boundFunction = bind(callback, arguments.length > 1 ? arguments[1] : void 0);
			var index = 0;
			var entry;
			while (index < entries.length) {
				entry = entries[index++];
				boundFunction(entry.value, entry.key, this);
			}
		},
		keys: function keys() {
			return new URLSearchParamsIterator(this, "keys");
		},
		values: function values() {
			return new URLSearchParamsIterator(this, "values");
		},
		entries: function entries() {
			return new URLSearchParamsIterator(this, "entries");
		}
	}, { enumerable: true });
	defineBuiltIn(URLSearchParamsPrototype, ITERATOR, URLSearchParamsPrototype.entries, { name: "entries" });
	defineBuiltIn(URLSearchParamsPrototype, "toString", function toString() {
		return getInternalParamsState(this).serialize();
	}, { enumerable: true });
	if (DESCRIPTORS) defineBuiltInAccessor(URLSearchParamsPrototype, "size", {
		get: function size() {
			return getInternalParamsState(this).entries.length;
		},
		configurable: true,
		enumerable: true
	});
	setToStringTag(URLSearchParamsConstructor, URL_SEARCH_PARAMS);
	if (!USE_NATIVE_URL) patchBody(NATIVE_URL_CARRIER);
	$({
		global: true,
		constructor: true,
		forced: !USE_NATIVE_URL
	}, { URLSearchParams: URLSearchParamsConstructor });
	module.exports = URLSearchParamsState;
}));
// node_modules/core-js-pure/modules/web.url-search-params.js
var require_web_url_search_params = /* @__PURE__ */ __commonJSMin((() => {
	require_web_url_search_params_constructor();
}));
// node_modules/core-js-pure/modules/web.url-search-params.delete.js
var require_web_url_search_params_delete = /* @__PURE__ */ __commonJSMin((() => {}));
// node_modules/core-js-pure/modules/web.url-search-params.has.js
var require_web_url_search_params_has = /* @__PURE__ */ __commonJSMin((() => {}));
// node_modules/core-js-pure/modules/web.url-search-params.size.js
var require_web_url_search_params_size = /* @__PURE__ */ __commonJSMin((() => {}));
// node_modules/core-js-pure/web/url-search-params.js
var require_url_search_params$2 = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	require_web_url_search_params();
	require_web_url_search_params_delete();
	require_web_url_search_params_has();
	require_web_url_search_params_size();
	module.exports = require_path().URLSearchParams;
}));
// node_modules/core-js-pure/internals/ie-null-prototype-bug.js
var require_ie_null_prototype_bug = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var fails = require_fails();
	module.exports = DESCRIPTORS && fails(function() {
		var object = Object.create(null);
		object[2] = 2;
		return !Object.getOwnPropertyDescriptor(object, 2);
	});
}));
// node_modules/core-js-pure/internals/object-enumeration-bug.js
var require_object_enumeration_bug = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var fails = require_fails();
	var defineProperty = Object.defineProperty;
	module.exports = function(METHOD_NAME) {
		var method = Object[METHOD_NAME];
		return !method || DESCRIPTORS && fails(function() {
			var read = "";
			var source = {
				a: 1,
				b: 2,
				c: 3
			};
			defineProperty(source, "b", { enumerable: false });
			defineProperty(source, "a", { get: function() {
				defineProperty(source, "b", {
					enumerable: true,
					get: function() {
						read += "b";
					}
				});
				defineProperty(source, "c", {
					enumerable: false,
					get: function() {
						read += "c";
					}
				});
			} });
			if (METHOD_NAME === "assign") method({}, source);
			else method(source);
			return read !== "b";
		});
	};
}));
// node_modules/core-js-pure/internals/object-assign.js
var require_object_assign = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var V8_NAMES_ORDER_BUG = require_v8_names_order_bug();
	var IE_NULL_PROTOTYPE_BUG = require_ie_null_prototype_bug();
	var uncurryThis = require_function_uncurry_this();
	var fails = require_fails();
	var objectEnumerationBug = require_object_enumeration_bug();
	var objectKeys = require_object_keys();
	var objectGetPrototypeOf = require_object_get_prototype_of();
	var ownKeys = require_own_keys();
	var getOwnPropertyDescriptorModule = require_object_get_own_property_descriptor();
	var getOwnPropertySymbolsModule = require_object_get_own_property_symbols();
	var toObject = require_to_object();
	var IndexedObject = require_indexed_object();
	var $assign = Object.assign;
	var concat = uncurryThis([].concat);
	module.exports = objectEnumerationBug("assign") || fails(function() {
		var A = {};
		var B = {};
		var symbol = Symbol("assign detection");
		var alphabet = "abcdefghijklmnopqrst";
		A[symbol] = 7;
		alphabet.split("").forEach(function(chr) {
			B[chr] = chr;
		});
		return $assign({}, A)[symbol] !== 7 || objectKeys($assign({}, B)).join("") !== alphabet;
	}) ? function assign(target, source) {
		var T = toObject(target);
		var argumentsLength = arguments.length;
		var index = 1;
		var getOwnPropertySymbols = getOwnPropertySymbolsModule.f;
		var getOwnPropertyDescriptor = getOwnPropertyDescriptorModule.f;
		while (argumentsLength > index) {
			var S = IndexedObject(arguments[index++]);
			var IE_WORKAROUND = IE_NULL_PROTOTYPE_BUG && objectGetPrototypeOf(S) === null;
			var keys = DESCRIPTORS && !V8_NAMES_ORDER_BUG ? ownKeys(S) : objectKeys(S);
			if ((!DESCRIPTORS || V8_NAMES_ORDER_BUG) && getOwnPropertySymbols) keys = concat(keys, getOwnPropertySymbols(S));
			var length = keys.length;
			var j = 0;
			var key, descriptor;
			while (length > j) {
				key = keys[j++];
				descriptor = DESCRIPTORS && getOwnPropertyDescriptor(S, key);
				if (!DESCRIPTORS || (descriptor ? descriptor.enumerable : IE_WORKAROUND && key in S)) T[key] = S[key];
			}
		}
		return T;
	} : $assign;
}));
// node_modules/core-js-pure/internals/string-multibyte.js
var require_string_multibyte = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this();
	var toIntegerOrInfinity = require_to_integer_or_infinity();
	var toString = require_to_string();
	var requireObjectCoercible = require_require_object_coercible();
	var charAt = uncurryThis("".charAt);
	var charCodeAt = uncurryThis("".charCodeAt);
	var stringSlice = uncurryThis("".slice);
	var createMethod = function(CONVERT_TO_STRING) {
		return function($this, pos) {
			var S = toString(requireObjectCoercible($this));
			var position = toIntegerOrInfinity(pos);
			var size = S.length;
			var first, second;
			if (position < 0 || position >= size) return CONVERT_TO_STRING ? "" : void 0;
			first = charCodeAt(S, position);
			return first < 55296 || first > 56319 || position + 1 === size || (second = charCodeAt(S, position + 1)) < 56320 || second > 57343 ? CONVERT_TO_STRING ? charAt(S, position) : first : CONVERT_TO_STRING ? stringSlice(S, position, position + 2) : (first - 55296 << 10) + (second - 56320) + 65536;
		};
	};
	module.exports = {
		codeAt: createMethod(false),
		charAt: createMethod(true)
	};
}));
// node_modules/core-js-pure/internals/create-property.js
var require_create_property = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var DESCRIPTORS = require_descriptors();
	var definePropertyModule = require_object_define_property();
	var createPropertyDescriptor = require_create_property_descriptor();
	module.exports = function(object, key, value) {
		if (DESCRIPTORS) definePropertyModule.f(object, key, createPropertyDescriptor(0, value));
		else object[key] = value;
	};
}));
// node_modules/core-js-pure/internals/is-array.js
var require_is_array = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var classof = require_classof_raw();
	module.exports = Array.isArray || function isArray(argument) {
		return classof(argument) === "Array";
	};
}));
// node_modules/core-js-pure/internals/delete-property-or-throw.js
var require_delete_property_or_throw = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var tryToString = require_try_to_string();
	var $TypeError = TypeError;
	module.exports = function(O, P) {
		if (!delete O[P]) throw new $TypeError("Cannot delete property " + tryToString(P) + " of " + tryToString(O));
	};
}));
// node_modules/core-js-pure/internals/array-method-is-strict.js
var require_array_method_is_strict = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var fails = require_fails();
	module.exports = function(METHOD_NAME, argument) {
		var method = [][METHOD_NAME];
		return !!method && fails(function() {
			method.call(null, argument || function() {
				return 1;
			}, 1);
		});
	};
}));
// node_modules/core-js-pure/internals/environment-ff-version.js
var require_environment_ff_version = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var firefox = require_environment_user_agent().match(/firefox\/(\d+)/i);
	module.exports = !!firefox && +firefox[1];
}));
// node_modules/core-js-pure/internals/environment-is-ie-or-edge.js
var require_environment_is_ie_or_edge = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var UA = require_environment_user_agent();
	module.exports = /MSIE|Trident/.test(UA);
}));
// node_modules/core-js-pure/internals/environment-webkit-version.js
var require_environment_webkit_version = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var userAgent = require_environment_user_agent();
	var webkit = !/Ladybird\//.test(userAgent) && userAgent.match(/AppleWebKit\/(\d+)\./);
	module.exports = !!webkit && +webkit[1];
}));
// node_modules/core-js-pure/modules/es.array.sort.js
var require_es_array_sort = /* @__PURE__ */ __commonJSMin((() => {
	var $ = require_export();
	var hasIndex = require_array_has_index();
	var createProperty = require_create_property();
	var isArray = require_is_array();
	var uncurryThis = require_function_uncurry_this();
	var aCallable = require_a_callable();
	var toObject = require_to_object();
	var lengthOfArrayLike = require_length_of_array_like();
	var deletePropertyOrThrow = require_delete_property_or_throw();
	var toString = require_to_string();
	var fails = require_fails();
	var DESCRIPTORS = require_descriptors();
	var internalSort = require_array_sort();
	var arrayMethodIsStrict = require_array_method_is_strict();
	var FF = require_environment_ff_version();
	var IE_OR_EDGE = require_environment_is_ie_or_edge();
	var V8 = require_environment_v8_version();
	var WEBKIT = require_environment_webkit_version();
	var defineProperty = Object.defineProperty;
	var test = [];
	var nativeSort = uncurryThis(test.sort);
	var FAILS_ON_UNDEFINED = fails(function() {
		test.sort(void 0);
	});
	var FAILS_ON_NULL = fails(function() {
		test.sort(null);
	});
	var STRICT_METHOD = arrayMethodIsStrict("sort");
	var STABLE_SORT = !fails(function() {
		if (V8) return V8 < 70;
		if (FF && FF > 3) return;
		if (IE_OR_EDGE) return true;
		if (WEBKIT) return WEBKIT < 603;
		var result = "";
		var code = 65, chr, value, index;
		for (; code < 76; code++) {
			chr = String.fromCharCode(code);
			switch (code) {
				case 66:
				case 69:
				case 70:
				case 72:
					value = 3;
					break;
				case 68:
				case 71:
					value = 4;
					break;
				default: value = 2;
			}
			for (index = 0; index < 47; index++) test.push({
				k: chr + index,
				v: value
			});
		}
		test.sort(function(a, b) {
			return b.v - a.v;
		});
		for (index = 0; index < test.length; index++) {
			chr = test[index].k.charAt(0);
			if (result.charAt(result.length - 1) !== chr) result += chr;
		}
		return result !== "DGBEFHACIJK";
	});
	var ACCESSES_SINGLE_ELEMENT = STABLE_SORT && DESCRIPTORS && fails(function() {
		var noop = function() {
			return 0;
		};
		var descriptor = { get: function() {
			throw 1;
		} };
		var array = defineProperty([0], 0, descriptor);
		var object = defineProperty({ length: 1 }, 0, descriptor);
		nativeSort(array);
		nativeSort(array, noop);
		nativeSort(object);
		nativeSort(object, noop);
	});
	var FORCED = FAILS_ON_UNDEFINED || !FAILS_ON_NULL || !STRICT_METHOD || !STABLE_SORT || ACCESSES_SINGLE_ELEMENT;
	var getSortCompare = function(comparefn) {
		return function(x, y) {
			if (y === void 0) return -1;
			if (x === void 0) return 1;
			if (comparefn !== void 0) return +comparefn(x, y) || 0;
			var xString = toString(x);
			var yString = toString(y);
			return xString === yString ? 0 : xString > yString ? 1 : -1;
		};
	};
	$({
		target: "Array",
		proto: true,
		forced: FORCED
	}, { sort: function sort(comparefn) {
		if (comparefn !== void 0) aCallable(comparefn);
		var array = toObject(this);
		var arrayLength;
		if (!STABLE_SORT || ACCESSES_SINGLE_ELEMENT) {
			arrayLength = lengthOfArrayLike(array);
			if (arrayLength < 2) return array;
		}
		if (STABLE_SORT && (!ACCESSES_SINGLE_ELEMENT || isArray(array))) return comparefn === void 0 ? nativeSort(array) : nativeSort(array, comparefn);
		var items = [];
		var itemsLength = 0;
		var index = 0, element;
		for (; index < arrayLength; index++) if (hasIndex(array, index)) {
			element = array[index];
			if (hasIndex(items, itemsLength)) createProperty(items, itemsLength, element);
			else items[itemsLength] = element;
			itemsLength++;
		}
		items.length = itemsLength;
		internalSort(items, getSortCompare(comparefn));
		index = 0;
		while (index < itemsLength) array[index] = items[index++];
		while (index < arrayLength) deletePropertyOrThrow(array, index++);
		return array;
	} });
}));
// node_modules/core-js-pure/internals/string-punycode.js
var require_string_punycode = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	require_es_array_sort();
	var uncurryThis = require_function_uncurry_this();
	var arraySort = uncurryThis(require_get_built_in_prototype_method()("Array", "sort"));
	var maxInt = 2147483647;
	var base = 36;
	var tMin = 1;
	var tMax = 26;
	var skew = 38;
	var damp = 700;
	var initialBias = 72;
	var initialN = 128;
	var delimiter = "-";
	var baseMinusTMin = base - tMin;
	var floor = Math.floor;
	var fromCharCode = String.fromCharCode;
	var charCodeAt = uncurryThis("".charCodeAt);
	var join = uncurryThis([].join);
	var lastIndexOf = uncurryThis("".lastIndexOf);
	var push = uncurryThis([].push);
	/**
	* Creates an array containing the numeric code points of each Unicode
	* character in the string. While JavaScript uses UCS-2 internally,
	* this function will convert a pair of surrogate halves (each of which
	* UCS-2 exposes as separate characters) into a single code point,
	* matching UTF-16.
	*/
	var ucs2decode = function(string) {
		var output = [];
		var counter = 0;
		var length = string.length;
		while (counter < length) {
			var value = charCodeAt(string, counter++);
			if (value >= 55296 && value <= 56319 && counter < length) {
				var extra = charCodeAt(string, counter++);
				if ((extra & 64512) === 56320) push(output, ((value & 1023) << 10) + (extra & 1023) + 65536);
				else {
					push(output, value);
					counter--;
				}
			} else push(output, value);
		}
		return output;
	};
	/**
	* Creates a string of a Unicode code point, a pair of surrogate halves
	* for a code point of a supplementary plane.
	*/
	var ucs2encode = function(codePoint) {
		return codePoint < 65536 ? fromCharCode(codePoint) : fromCharCode(55232 + (codePoint >> 10), 56320 + (codePoint & 1023));
	};
	/**
	* Converts a digit/integer into a basic code point.
	*/
	var digitToBasic = function(digit) {
		return digit + 22 + 75 * (digit < 26);
	};
	/**
	* Bias adaptation function as per section 3.4 of RFC 3492.
	* https://datatracker.ietf.org/doc/html/rfc3492#section-3.4
	*/
	var adapt = function(delta, numPoints, firstTime) {
		var k = 0;
		delta = firstTime ? floor(delta / damp) : delta >> 1;
		delta += floor(delta / numPoints);
		while (delta > baseMinusTMin * tMax >> 1) {
			delta = floor(delta / baseMinusTMin);
			k += base;
		}
		return floor(k + (baseMinusTMin + 1) * delta / (delta + skew));
	};
	var encodeDelta = function(delta, bias, output) {
		var k = base;
		while (true) {
			var t = k <= bias ? tMin : k >= bias + tMax ? tMax : k - bias;
			if (delta < t) break;
			var deltaMinusT = delta - t;
			var baseMinusT = base - t;
			push(output, fromCharCode(digitToBasic(t + deltaMinusT % baseMinusT)));
			delta = floor(deltaMinusT / baseMinusT);
			k += base;
		}
		push(output, fromCharCode(digitToBasic(delta)));
	};
	var buildTree = function(tree) {
		var length = tree.length;
		for (var i = 1; i < length; i++) {
			var j = i + (i & -i);
			if (j < length) tree[j] += tree[i];
		}
	};
	var countBefore = function(tree, index) {
		var count = 0;
		for (; index > 0; index -= index & -index) count += tree[index];
		return count;
	};
	var addPosition = function(tree, index) {
		for (index++; index < tree.length; index += index & -index) tree[index]++;
	};
	/**
	* Converts a string of Unicode symbols (e.g. a domain name label) to a
	* Punycode string of ASCII-only symbols.
	* Returns `null` on overflow.
	*/
	var encode = function(input) {
		var output = [];
		var order = [];
		var tree = [0];
		input = ucs2decode(input);
		var n = initialN;
		var delta = 0;
		var bias = initialBias;
		var i = 0, currentValue, count;
		for (; i < input.length; i++) {
			currentValue = input[i];
			tree[i + 1] = currentValue < 128 ? 1 : 0;
			if (currentValue < 128) push(output, fromCharCode(currentValue));
			else push(order, i);
		}
		arraySort(order, function(a, b) {
			return input[a] - input[b] || a - b;
		});
		buildTree(tree);
		var basicLength = output.length;
		var handledCPCount = basicLength;
		if (basicLength) push(output, delimiter);
		var start = 0;
		while (start < order.length) {
			var m = input[order[start]];
			var end = start;
			while (end < order.length && input[order[end]] === m) end++;
			var handledBefore = handledCPCount;
			if (m - n > floor((maxInt - delta) / (handledBefore + 1))) return null;
			delta += (m - n) * (handledBefore + 1);
			n = m;
			var previousCount = 0;
			for (i = start; i < end; i++) {
				count = countBefore(tree, order[i]);
				if (count - previousCount > maxInt - delta) return null;
				delta += count - previousCount;
				previousCount = count;
				encodeDelta(delta, bias, output);
				bias = adapt(delta, handledBefore + 1, handledCPCount === basicLength);
				delta = 0;
				handledCPCount++;
			}
			count = handledBefore - previousCount;
			if (count > maxInt - delta) return null;
			delta += count;
			if (end < order.length) for (i = start; i < end; i++) addPosition(tree, order[i]);
			delta++;
			n++;
			start = end;
		}
		return join(output, "");
	};
	/**
	* Converts a basic code point into a digit/integer.
	*/
	var basicToDigit = function(code) {
		return code > 47 && code < 58 ? code - 22 : code > 64 && code < 91 ? code - 65 : code > 96 && code < 123 ? code - 97 : base;
	};
	/**
	* Converts a Punycode string of ASCII-only symbols to a string of Unicode symbols.
	* Returns `null` on malformed input, overflow, or a result that is not a sequence of scalar values.
	* https://datatracker.ietf.org/doc/html/rfc3492#section-6.2
	*/
	var decode = function(input) {
		var inputLength = input.length;
		var basicLength = lastIndexOf(input, delimiter);
		var codePoints = [];
		var positions = [];
		var output = [];
		var tree = [0];
		var n = initialN;
		var i = 0;
		var bias = initialBias;
		var index, oldi, w, k, digit, t, length, step, slot, next;
		if (basicLength < 0) basicLength = 0;
		length = basicLength;
		for (index = basicLength ? basicLength + 1 : 0; index < inputLength;) {
			oldi = i;
			w = 1;
			for (k = base;; k += base) {
				if (index >= inputLength) return null;
				digit = basicToDigit(charCodeAt(input, index++));
				if (digit >= base || digit > floor((maxInt - i) / w)) return null;
				i += digit * w;
				t = k <= bias ? tMin : k >= bias + tMax ? tMax : k - bias;
				if (digit < t) break;
				if (w > floor(maxInt / (base - t))) return null;
				w *= base - t;
			}
			length++;
			bias = adapt(i - oldi, length, oldi === 0);
			if (floor(i / length) > maxInt - n) return null;
			n += floor(i / length);
			i %= length;
			if (n > 1114111 || n > 55295 && n < 57344) return null;
			push(codePoints, n);
			push(positions, i++);
		}
		for (index = 1; index <= length; index++) tree[index] = index & -index;
		for (step = 1; step << 1 <= length;) step <<= 1;
		for (index = codePoints.length - 1; index >= 0; index--) {
			slot = 0;
			k = positions[index];
			for (w = step; w; w >>= 1) {
				next = slot + w;
				if (next <= length && tree[next] <= k) {
					slot = next;
					k -= tree[next];
				}
			}
			output[slot] = ucs2encode(codePoints[index]);
			for (slot++; slot <= length; slot += slot & -slot) tree[slot]--;
		}
		for (index = 0, slot = 0; index < basicLength; slot++) if (output[slot] === void 0) output[slot] = fromCharCode(charCodeAt(input, index++));
		return join(output, "");
	};
	module.exports = {
		decode,
		encode,
		ucs2decode,
		ucs2encode
	};
}));
// node_modules/core-js-pure/internals/url-idna-data.js
var require_url_idna_data = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = {
		valid: "gFHBBBCBBBCECDBDBXBHbHBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBDBBCBBBBBBDBBBBBBBCBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBCBBBBBBBCBBBCBDCEBCBDDCBCBBBBBCBBCBBCBDBBBCDBHKBBBBBBBBBBBBBBCBBBBBBBBBBBBBBBBBCEBDBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBHCBCCBBEBBBBBBBBdTJbFGCFdNCBDJBbGBBBBBBBBDDSBbBbJIBBBBBBBBBBBBBBBBBBBBBBBBBDBCBBBCCbZbWBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBJBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBCBBBBBBBBBBBBCBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBbPbUBDCDBcFGbBEGRWBdKEdWBbWCcHCdXOcHCbXCPBbCCBBLFbGHcXBeNIbKBICCCWBHBBDECJCCCEIBIECZCDBGECCWBHBBCBCCCBBFECCDDBKBJRKDBJBDBWBHBCBFCKBDBDCBPECMHHBDBICCCWBHBCBFCJCCCDFFHFCSKCBGDDBEDCBBBCDCDDDMEFDDBECBGBOVFNBDBXBQCJBDBEHCBDBCCECKHWBDBXBKBFCJBDBEHCFDBECKBDMNBDBbZBDBGEQCbABDBSDYBJBBCHDBEGBBBIGKCDMbYBHEbDbLCBBBFBYBBBMBKCFBBBHBKECbGMBcCBEBEBEBEBEBMBDECBBFHBRBEBEBEBEBEBMBDBPBNbLgEbWbSBdUCiYBECHBBBECbPBECbHBECHBBBECPBcFBECcPCbGDbAGdIKyQBbCDdLHWJYJUMNBDBCMcACbOCKGKGLFKGdLHbRFcSKbFBMEMEBDbQCFLbSEbAGLDcKCcNBbDCLGKGOCcNPcZBgKIcIDPDbZKBcBIIbRFbSDBLBSBbCNBbIbLcMBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBFCCBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBJIGKIIIIGKIIIIBBBBBBBBBBBBBbZCEBPBJDDCIDBEOBVCCBBFBMDBIDCBCEBBBIDNBHbWBQIBbCLbHTBDBLBCCFCDBBBBBBBEBLBGEFGbWDBFBCEgACBCjOCjVWLgEbyNBdZDdXBfVCfIbWbWBBDCBBBBBBEBBCBGFBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBIBBBEBBFbTBBFBCcEIBOYJHBHBHBHBHBHBHBHBeWCEbCbABEBdFkKBBbZBBDFBdICCCCBdRGbRdSCOcSKQcUIbVBoUbqqFDcDJnKVBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBTBBBBBBBBBBBBBBBBBBBBBBBBBBBBCdMIbIBBBBBBBBBBBBBDBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBIBBBBCBBBBBBBBEBBBCBBBDBBBBBBBBBBBBBBBBBBBBFBFBBBBBBBBBBBBBBBEBBBCBBBBBBBBBBBBBBBbACCbZDKGcEIcSIMGeMLbEDdABLEbHBcDJOCKCdZYbCKGCGCGJHBHBbSEJBCdGbUCKGqnSMXEbXmxMCBBBCKBBBBCCDjKBfRbHnZScMCcCIbTDbGQVCbSBpGMBbABTBCBPCObIeTFDEbTDdKBNDBbVbUfAbDDbXPbCEbKJbEFbRFbEBbLEOdEeOCKbUbKEbOIcALBbNLBPBHBCDcAMlZJWKIYBeXGCBBbSBCDBCXBcUIJbWTBCFbHDbBFbBbMcEEUCbYBCFIBDBbDCDEKHJHcMbGbNEMJcCDbDCbBFbAHEMHdCcVePbZHbUIKGQZbDICiAbFBbQBDCCQGBbMBcEIbQWbAbMbCUXJdAEbKJcKBFNZHKGcBBSIbNJdSBULSBbVcKHBBBEBPBLGcHFKGEBICCCWBHBCBFBKCCCDCBGBFHCHDFLKBBCBBbMBKBBCBBEBKBCICbDdOBFbEcUIKgKcCCbMbIcRLKGNTcGGKGUbCbBCPEXhDcIfCbZMICBCIBCBbEBCCMJKcSICbUCLbBcUIdFNcVHLdHIdKbIOKGJBbTBOKbDDbGCWBOcVHBCBbSDBBCBJIKGGBCBbLBCBGHKGbSEKGCjEZHRBbPDbDdHBPbYNbjNdYmMMlZdkZdVNbpGQWKfxRFwLkdDcGcoSvXHbFBKEdDBKGbECGKcSKKBHBVFTqQcGiWcHbGZbScXEcFHRcMFLHJkyDbKbIdReLNbjEObZlkNEBHBCBlFECJBbDDCBOFHpGdkUeDFNDJHKCEfvKiGbKDDqUGXBDIbHCbUCXJeMcIjMKdQHOIcMGfDKbYcKUMUMdJJZbsPzCPFBPdCbDbmHcMBHBBBCBDBWBBBBBBBDBBBBBBBBBBBBBDOFBBeBHBRCHBCBFdWBeIbTDOCKECmIbFRcGFBrWbQiGbREBhKbFBWICiQHBEBCBPBhPCQcXbQEKECbeFcQcYcJqSCkKbSEdWMPCPBPBbLVFbFBbGbADbJBbEcDbAdSGfYblYCRDNDiMEMEbCEcEIKGbOIbECMECOJbNnGIOCNDcTBBDSBNDMFfRBdOKBbnPclfCbGgmPBioCClbLPxYgrQhhZFmoOcgxIqtS",
		bidiR: "ceOBBBCBCBJbLTBCBBBNbWbIDBdXPCHCKXBbEbDdLLcGJCEBDYEBJBDBHbPFbYQbQdnzSRbaMBdqAkYEiRPbMKgJGcXKsQbMGbFbHjGbQDbEOWRcSLbXEeJddvDiAdEbIHbmX",
		bidiAN: "ckUKBCdvnFbAkSbF",
		bidiEN: "cqIKdrkHbB",
		bidiNSM: "bdOeIkPHkDbTBBBCBCBDcSLbWVQBdXHCGCCBEbJBbEbBdNLcGJJBYEBJBDBFbRDcHJbQcFcDBBBEIEBDHKCbDBcGBEEIBUCbAFcFBERbECDBLCcFBEIEBUCWIcGBCBBEIKLCbEBcJBMBbYBDBcDBBDFRLCbDBcGBPCUCbCCcFCEEIBUCbDBcUBHFdMBCHMIdUBCJLHcVCbBBBBBBcDOBFBCFbWJBdYEBGBCCCZCEDQENBCCGBPBbbBDbkKDbDCbECbECcPHIBCLJBgLCbIBeODECJBGDiLCCBcGBBJBBCIGNbWdGbWBBEbXJMCbGECCBDcEBBCDBBDcGICCfWDBNBHEBGBDChQcMbbSbHeoCDfLBdSbGvIEeDCbsqEEBKbGCdCCkMBDBEBZCFBfVCbASNBbMIZLbUDbWBCECCbNBcPGCCCCMBIBbVBbZBBDCCFCBBbQCIBjEBCBEBbdzSBbdPQblLBiSBfTFcmGPbOIgJCwBEcNFmFCbEFbGQcSLbXEeTBcCPbPBCCKDbXECCHBcJDbKFBIcKBMCcAJKECBdRDCBBCGBCBgBBDIVCcFCDBbLPcSGNBBBBBOCdHICDBBXBdGGBBECBCjEEGCBCbBCdHICBBCeCBBBCGBBdXBBBCEBFjZJBCjWCBBEBfOIEBbGGCCbOGCEIBJGCDbUNBChQBBDBBhTOdGWCHBCBCeSVBBcUCDBBBdKBjYCLCcAFFBBBXBhxTBGPqyYMDDdsAFcHHboIBcLEdDBbdbKCgyZcTsMCcKDRICHbEEfSDWCcxFcDEbYIBOBWVcaIfOgEHoLBcJEtOEjUCjJBCBHCFBsGHeFH",
		bidiNeutral: "gFcDbFBrHCHOCbCBReNBeYBpNGeOCBCBBBCdMBeLBKBkIEtKCHBjLBjXIeVHrGBjQEbqOKdYBzQCmGBUbBlXGfWbIchOhDcLcWcIqMcRbABbeKBnBjWbdOiVGOHjWtXDZPBGBFDdSBdMBhObMkoGcMbguIcDmODdVBKCeYbIdYBgDEMCcGEbdACbelBwBcRCbaWBcKcZDRcvUBuRHvMBnPJoNUcgWNdoQbDbehCBbiwZbdMbcTCVcODBhEdJcxLbDczQBenOwEcJDcJBgWcbYBboQ",
		mark: "dkTBcDBCDIEBCbYCcGDGGKBbRBcGDcOBcGDIEcBCcGBBBGGKBdYCBMKBbPDcJEcJCcGOJCbCBOCcGDFHKBbQCcXDGISCmSCcLBgPCEBGBCCZCKDCHVCCGCBKDclSBbEBeZBHIBCnIECJBGiQCcGBBBJBBCIGfPBbWBELcJBbEBECCBcIBCDBBDCbWIICgPBVBhhECbtlBCCBdKCbYQfMCbVBbWCECCDeGCCCYBbTBBBeFBCCFBjDCBCBCBBblxJBBBeXBbTDECeLBYCcHBbWDJCNBdPDDCBBgODbFCcGCBNJBKCdGDHMBBdXDICDBeCDGBBECBjDDGECBeJDICBBeFBBCGBdZBBCEBkBDJBjNJEBCBBBfMDIEEBbICbWBbDCcKBhTBDBBBhRBOCeBBHBCBiFFECBBnMCMBbWCICBByyYDfjGcDeACbkxNCGGiNDMBbGC",
		transparent: "evNBGBfmHBBBFBdsmMCvUBczqXB",
		joiningL: "cluOBblgKBJBvGBsEWiMB",
		joiningR: "ciKEBBBBFEVBbODUSbMBCJBBBBCCBBYCbGBEFEBJBBBBBCBbDBLDPCEBBCDChQBFCBBKBBDOBBbALBbBDBBCCGBdtsTBBBBCDFKBDBCBKBfPBBDDBCBBCBBXEoJBpZBeIBbGBbFCcKDCCCBECFB",
		joiningD: "ciIBFBBBBFENBHBCbJCJPSbMBCJBBBBCbODCBSDFEBJBBBBBCbFLDPCEBBCDCGcWbHdIFCBBKBBKBBECBbDBCFBBQKFCCGBPfuCBYdLObIBBccjTbYblfYFOEBFBDKEfPBBBDDBCBBCBbCCnAbHBBpZCBCeADBRMDbCECMbUBBCEBCCBCBBCBFBdehZbI",
		virama: "dnPBeXBeXBeXBeXBeXBeXBeXBeFCQBeUBeHBeXBhTBgYCcpLCbEBgBBzDBiTBdXCcSCgqTBbukKBbLBfVBfMBeEBlXBjMBbjsRBchIBbPBOBcFBeRCfJBeMBgYBdUBeYDeJBeXBjSBeXBeOBeMBkJBjZCgFBdFBSBdDBqFBkACdDBqJCyzCB",
		sensitive: [
			"dkPBgsEOvYCjDPdgxLHbuGBfTFcvACcdCBjJBhLCgWCdDBBBIBDDJBOPmDBIGDCjBBIEDCeWBbgbWFcHHbevNBqtDH",
			"djNBchtABbheDChlABcaYB",
			"diYOhzTBdpgWBDBdaMBcwdKbRdlPH",
			"faHCgiREdrnMBSBdDBbaEBBC",
			"daRBiFBlMBdudPEuWLbmOBlEBblYCcaUB",
			"fpABdxeJBcxmLHqVE",
			"kdJCcboLBbmvECdzNBEBCBECEBbgvKC",
			"dgQIbQJbhPBecUBbkDObfFBdnmDEjABdbqBB",
			"dyqFDgeBCcvfGBbqYE",
			"dgPBdrwZBIBHBJBcwAFchWEFHbMBCBGIEDbdhDMFBeqDBDEbtqPC",
			"kdZPCMdolACddtVBCBHCFB",
			"ceYChzOCMFdojAFbGKcvnXClJDICCBbGC"
		],
		sentinels: [
			"ࣿ",
			"ࣣ",
			"ࣔ",
			"഻",
			"߽",
			"຺",
			"ᪿ",
			"࢘",
			"𐻽",
			"ࢗ",
			"᫏",
			"׈"
		]
	};
}));
// node_modules/core-js-pure/internals/url-domain-to-ascii.js
var require_url_domain_to_ascii = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var uncurryThis = require_function_uncurry_this_clause();
	var punycode = require_string_punycode();
	var data = require_url_idna_data();
	var fromCharCode = String.fromCharCode;
	var fromCodePoint = punycode.ucs2encode;
	var toCodePoints = punycode.ucs2decode;
	var normalize = uncurryThis("".normalize);
	var charAt = uncurryThis("".charAt);
	var charCodeAt = uncurryThis("".charCodeAt);
	var exec = uncurryThis(/./.exec);
	var join = uncurryThis([].join);
	var push = uncurryThis([].push);
	var split = uncurryThis("".split);
	var stringIndexOf = uncurryThis("".indexOf);
	var stringSlice = uncurryThis("".slice);
	var toLowerCase = uncurryThis("".toLowerCase);
	var NON_ASCII = /[^\u0000-\u007F]/;
	var SEPARATORS = /[.\u3002\uFF0E\uFF61]/;
	var MATH_LATIN_CHARACTERS = "ℂℇℊℋℌℍℎℏℐℑℒℓℕℙℚℛℜℝℤℨℬℭℯℰℱℳℴℹⅅⅆⅇⅈⅉ";
	var MATH_LATIN_MAPPING = "cɛghhhhħiillnpqrrrzzbceefmoiddeij";
	var CYRILLIC_MAPPING = "вдосттъѣꙋ";
	var SUPPLEMENTARY_CAPITALS = [
		[
			66560,
			66599,
			40
		],
		[
			66736,
			66771,
			40
		],
		[
			68736,
			68786,
			64
		],
		[
			71840,
			71871,
			32
		],
		[
			125184,
			125217,
			34
		]
	];
	var L = 0;
	var R = 1;
	var AN = 2;
	var EN = 3;
	var NSM = 4;
	var NEUTRAL = 5;
	var tables = {};
	var untrusted = [];
	var NFC_SUPPORT = false;
	var NFKC_SUPPORT = false;
	var initialized = false;
	var unpack = function(packed) {
		var result = [];
		var value = 0;
		var code = 0;
		var index = 0;
		var digit;
		for (; index < packed.length; index++) {
			digit = charCodeAt(packed, index);
			if (digit > 96) value = value * 26 + digit - 97;
			else {
				push(result, code += value * 26 + digit - 65);
				value = 0;
			}
		}
		return result;
	};
	var inTable = function(table, code) {
		var low = 0;
		var high = table.length;
		var middle;
		while (low < high) {
			middle = low + high >> 1;
			if (table[middle] > code) high = middle;
			else low = middle + 1;
		}
		return low % 2 === 1;
	};
	var has = function(name, code) {
		return inTable(tables[name] || (tables[name] = unpack(data[name])), code);
	};
	var initialize = function() {
		var index = 0;
		initialized = true;
		if (!normalize) return;
		NFC_SUPPORT = normalize("Å", "NFC") === "Å";
		NFKC_SUPPORT = normalize("ﬃ", "NFKC") === "ffi";
		if (NFC_SUPPORT) {
			for (; index < data.sentinels.length; index++) if (charAt(normalize("́" + data.sentinels[index] + "̖", "NFC"), 0) === "́") push(untrusted, unpack(data.sensitive[index]));
		}
	};
	var isValid = function(code) {
		return code < 128 ? code < 65 || code > 90 : has("valid", code);
	};
	var isIgnored = function(code) {
		return code === 173 || code === 847 || code === 8203 || code === 12644 || code === 65279 || code === 65440 || code >= 4447 && code <= 4448 || code >= 6068 && code <= 6069 || code >= 6155 && code <= 6159 || code >= 8288 && code <= 8292 || code >= 8298 && code <= 8303 || code >= 65024 && code <= 65039 || code >= 113824 && code <= 113827 || code >= 119155 && code <= 119162 || code >= 917760 && code <= 917999;
	};
	var isUnassignedMathematical = function(code) {
		switch (code) {
			case 119893:
			case 119965:
			case 119968:
			case 119969:
			case 119971:
			case 119972:
			case 119975:
			case 119976:
			case 119981:
			case 119994:
			case 119996:
			case 120004:
			case 120070:
			case 120075:
			case 120076:
			case 120085:
			case 120093:
			case 120122:
			case 120127:
			case 120133:
			case 120135:
			case 120136:
			case 120137:
			case 120145: return true;
		}
		return false;
	};
	var mapCodePoint = function(code, character) {
		var index, range;
		if (code >= 119808 && code <= 120483) return fromCharCode(97 + (code - 119808) % 26);
		if (code >= 120782 && code <= 120831) return fromCharCode(48 + (code - 120782) % 10);
		if (code >= 8450 && code <= 8521) {
			index = stringIndexOf(MATH_LATIN_CHARACTERS, character);
			if (index !== -1) return charAt(MATH_LATIN_MAPPING, index);
		}
		if (code >= 65281 && code <= 65374) return toLowerCase(fromCharCode(code - 65248));
		if (code >= 5112 && code <= 5117) return fromCharCode(code - 8);
		if (code >= 43888 && code <= 43967) return fromCharCode(code - 38864);
		if (code >= 4256 && code <= 4301) return fromCharCode(code + 7264);
		if (code >= 7296 && code <= 7304) return charAt(CYRILLIC_MAPPING, code - 7296);
		if (code >= 8064 && code <= 8111) return fromCharCode((code & 7) + (code < 8080 ? 7936 : code < 8096 ? 7968 : 8032)) + "ι";
		if (code > 65535) for (index = 0; index < SUPPLEMENTARY_CAPITALS.length; index++) {
			range = SUPPLEMENTARY_CAPITALS[index];
			if (code >= range[0] && code <= range[1]) return fromCodePoint(code + range[2]);
		}
		switch (code) {
			case 120484: return "ı";
			case 120485: return "ȷ";
			case 120486: return "ss";
			case 837: return "ι";
			case 304: return "i̇";
			case 398: return "ǝ";
			case 931: return "σ";
			case 8114: return "ὰι";
			case 8115:
			case 8124: return "αι";
			case 8116: return "άι";
			case 8119: return "ᾶι";
			case 8130: return "ὴι";
			case 8131:
			case 8140: return "ηι";
			case 8132: return "ήι";
			case 8135: return "ῆι";
			case 8178: return "ὼι";
			case 8179:
			case 8188: return "ωι";
			case 8180: return "ώι";
			case 8183: return "ῶι";
		}
		return toLowerCase(character);
	};
	var mapDomain = function(domain) {
		var codePoints = toCodePoints(domain);
		var result = "";
		var index = 0;
		var code, character, compatible, pieces, pieceIndex, piece;
		for (; index < codePoints.length; index++) {
			code = codePoints[index];
			character = fromCodePoint(code);
			if (code < 128) result += toLowerCase(character);
			else if (has("valid", code)) result += character;
			else if (isIgnored(code)) continue;
			else if (code === 12290 || code === 65294 || code === 65377) result += ".";
			else if (isUnassignedMathematical(code)) return null;
			else {
				compatible = !NFKC_SUPPORT ? character : code < 256 ? stringSlice(normalize(character + "一", "NFKC"), 0, -1) : normalize(character, "NFKC");
				if (compatible === character) result += mapCodePoint(code, character);
				else {
					if (exec(SEPARATORS, compatible)) return null;
					pieces = toCodePoints(compatible);
					for (pieceIndex = 0; pieceIndex < pieces.length; pieceIndex++) {
						piece = pieces[pieceIndex];
						result += piece === 962 ? "σ" : isValid(piece) ? fromCodePoint(piece) : mapCodePoint(piece, fromCodePoint(piece));
					}
				}
			}
		}
		return result;
	};
	var isTransparent = function(code) {
		return has("bidiNSM", code) || has("transparent", code);
	};
	var checkJoiners = function(codePoints) {
		var length = codePoints.length;
		var index = 0;
		var code, cursor;
		for (; index < length; index++) {
			code = codePoints[index];
			if (code !== 8204 && code !== 8205) continue;
			if (index && has("virama", codePoints[index - 1])) continue;
			if (code === 8205) return false;
			for (cursor = index - 1; cursor >= 0 && isTransparent(codePoints[cursor]);) cursor--;
			if (cursor < 0 || !(has("joiningL", codePoints[cursor]) || has("joiningD", codePoints[cursor]))) return false;
			for (cursor = index + 1; cursor < length && isTransparent(codePoints[cursor]);) cursor++;
			if (cursor === length || !(has("joiningR", codePoints[cursor]) || has("joiningD", codePoints[cursor]))) return false;
		}
		return true;
	};
	var isValidLabel = function(codePoints) {
		var length = codePoints.length;
		var index = 0;
		var code, guard;
		for (; index < length; index++) {
			code = codePoints[index];
			if (!isValid(code)) return false;
			for (guard = 0; guard < untrusted.length; guard++) if (inTable(untrusted[guard], code)) return false;
		}
		code = codePoints[0];
		return !(code > 767 && (has("bidiNSM", code) || has("mark", code))) && checkJoiners(codePoints);
	};
	var bidiClass = function(code) {
		if (code < 128) return code > 96 && code < 123 ? L : code > 47 && code < 58 ? EN : NEUTRAL;
		return has("bidiR", code) ? R : has("bidiAN", code) ? AN : has("bidiEN", code) ? EN : has("bidiNSM", code) ? NSM : has("bidiNeutral", code) ? NEUTRAL : L;
	};
	var checkBidi = function(codePoints) {
		var first = bidiClass(codePoints[0]);
		var rtl = first === R;
		var last = first;
		var hasEN = false;
		var hasAN = false;
		var index = 0;
		var type;
		if (!rtl && first !== L) return false;
		for (; index < codePoints.length; index++) {
			type = bidiClass(codePoints[index]);
			if (type === NSM) continue;
			if (type === EN) hasEN = true;
			else if (type === AN) hasAN = true;
			if (rtl ? type === L : type === R || type === AN) return false;
			last = type;
		}
		return rtl ? (last === R || last === EN || last === AN) && !(hasEN && hasAN) : last === L || last === EN;
	};
	module.exports = function(domain) {
		var labels, validated, index, label, codePoints, bidi, cursor, code, encoded;
		if (!exec(NON_ASCII, domain)) return domain === "" ? null : toLowerCase(domain);
		if (!initialized) initialize();
		domain = mapDomain(domain);
		if (domain === null) return null;
		if (NFC_SUPPORT) domain = normalize(domain, "NFC");
		labels = split(domain, ".");
		validated = [];
		bidi = false;
		for (index = 0; index < labels.length; index++) {
			label = labels[index];
			if (stringSlice(label, 0, 4) === "xn--") {
				if (exec(NON_ASCII, label)) return null;
				label = punycode.decode(stringSlice(label, 4));
				if (label === null || !exec(NON_ASCII, label) || stringSlice(label, 0, 4) === "xn--") return null;
				if (NFC_SUPPORT && normalize(label, "NFC") !== label) return null;
			}
			codePoints = toCodePoints(label);
			if (!isValidLabel(codePoints)) return null;
			for (cursor = 0; !bidi && cursor < codePoints.length; cursor++) {
				code = codePoints[cursor];
				bidi = code > 1423 && (has("bidiR", code) || has("bidiAN", code));
			}
			if (exec(NON_ASCII, label)) {
				encoded = punycode.encode(label);
				if (encoded === null) return null;
				label = "xn--" + encoded;
			}
			labels[index] = label;
			push(validated, codePoints);
		}
		if (bidi) {
			for (index = 0; index < validated.length; index++) if (validated[index].length && !checkBidi(validated[index])) return null;
		}
		domain = join(labels, ".");
		return domain === "" ? null : domain;
	};
}));
// node_modules/core-js-pure/modules/web.url.constructor.js
var require_web_url_constructor = /* @__PURE__ */ __commonJSMin((() => {
	var $ = require_export();
	var DESCRIPTORS = require_descriptors();
	var fails = require_fails();
	var USE_NATIVE_URL = require_url_constructor_detection();
	var ENVIRONMENT = require_environment();
	var globalThis = require_global_this();
	var bind = require_function_bind_context();
	var uncurryThis = require_function_uncurry_this();
	var uncurryThisAccessor = require_function_uncurry_this_accessor();
	var defineBuiltIn = require_define_built_in();
	var defineBuiltInAccessor = require_define_built_in_accessor();
	var anInstance = require_an_instance();
	var hasOwn = require_has_own_property();
	var assign = require_object_assign();
	var getPrototypeOf = require_object_get_prototype_of();
	var setPrototypeOf = require_object_set_prototype_of();
	var arraySlice = require_array_slice_simple();
	var multibyte = require_string_multibyte();
	var domainToASCII = require_url_domain_to_ascii();
	var percentCoding = require_url_percent_coding();
	var $toString = require_to_string();
	var toUSVString = require_to_usv_string();
	var setToStringTag = require_set_to_string_tag();
	var validateArgumentsLength = require_validate_arguments_length();
	var URLSearchParamsState = require_web_url_search_params_constructor();
	var InternalStateModule = require_internal_state();
	var setInternalState = InternalStateModule.set;
	var hasInternalState = InternalStateModule.has;
	var getInternalURLState = InternalStateModule.getterFor("URL");
	var percentDecode = percentCoding.decode;
	var percentEncode = percentCoding.encode;
	var codeAt = multibyte.codeAt;
	var charAtMultibyte = multibyte.charAt;
	var NativeURL = globalThis.URL;
	var NativeURLPrototype = NativeURL && NativeURL.prototype;
	var TypeError = globalThis.TypeError;
	var parseInt = globalThis.parseInt;
	var floor = Math.floor;
	var pow = Math.pow;
	var charAt = uncurryThis("".charAt);
	var exec = uncurryThis(/./.exec);
	var join = uncurryThis([].join);
	var numberToString = uncurryThis(1.1.toString);
	var pop = uncurryThis([].pop);
	var push = uncurryThis([].push);
	var replace = uncurryThis("".replace);
	var split = uncurryThis("".split);
	var stringSlice = uncurryThis("".slice);
	var toLowerCase = uncurryThis("".toLowerCase);
	var unshift = uncurryThis([].unshift);
	var INVALID_AUTHORITY = "Invalid authority";
	var INVALID_SCHEME = "Invalid scheme";
	var INVALID_HOST = "Invalid host";
	var INVALID_PORT = "Invalid port";
	var ALPHA = /[a-z]/i;
	var ALPHANUMERIC_PLUS_MINUS_DOT = /[\d+\-.a-z]/i;
	var DIGIT = /\d/;
	var HEX_START = /^0x/i;
	var OCT = /^[0-7]+$/;
	var DEC = /^\d+$/;
	var HEX = /^[\da-f]+$/i;
	var FORBIDDEN_DOMAIN_CODE_POINT = /[\u0000-\u0020#%/:<>?@[\\\]^|\u007F]/;
	var FORBIDDEN_HOST_CODE_POINT = /[\0\t\n\r #/:<>?@[\\\]^|]/;
	var LEADING_C0_CONTROL_OR_SPACE = /^[\u0000-\u0020]+/;
	var TRAILING_C0_CONTROL_OR_SPACE = /(^|[^\u0000-\u0020])[\u0000-\u0020]+$/;
	var TAB_AND_NEW_LINE = /[\t\n\r]/g;
	var EOF;
	var NATIVE_FALLBACK = "about:blank";
	var nativeSetHref = setPrototypeOf && (ENVIRONMENT === "DENO" || ENVIRONMENT === "BUN" || ENVIRONMENT === "NODE") && !fails(function() {
		return hasInternalState(new NativeURL(NATIVE_FALLBACK));
	}) && uncurryThisAccessor(NativeURLPrototype, "href", "set");
	var stringToCodePoints = function(string) {
		var result = [];
		var index = 0;
		var chr;
		while (index < string.length) {
			chr = charAtMultibyte(string, index);
			push(result, chr);
			index += chr.length;
		}
		return result;
	};
	var endsInNumber = function(input) {
		var parts = split(input, ".");
		var last, hexPart;
		if (parts[parts.length - 1] === "") {
			if (parts.length === 1) return false;
			parts.length--;
		}
		last = parts[parts.length - 1];
		if (exec(DEC, last)) return true;
		if (exec(HEX_START, last)) {
			hexPart = stringSlice(last, 2);
			return hexPart === "" || !!exec(HEX, hexPart);
		}
		return false;
	};
	var parseIPv4 = function(input) {
		var parts = split(input, ".");
		var partsLength, numbers, index, part, radix, number, ipv4;
		if (parts.length && parts[parts.length - 1] === "") parts.length--;
		partsLength = parts.length;
		if (partsLength > 4) return null;
		numbers = [];
		for (index = 0; index < partsLength; index++) {
			part = parts[index];
			if (part === "") return null;
			radix = 10;
			if (part.length > 1 && charAt(part, 0) === "0") {
				radix = exec(HEX_START, part) ? 16 : 8;
				part = stringSlice(part, radix === 8 ? 1 : 2);
			}
			if (part === "") number = 0;
			else {
				if (!exec(radix === 10 ? DEC : radix === 8 ? OCT : HEX, part)) return null;
				number = parseInt(part, radix);
			}
			push(numbers, number);
		}
		for (index = 0; index < partsLength; index++) {
			number = numbers[index];
			if (index === partsLength - 1) {
				if (number >= pow(256, 5 - partsLength)) return null;
			} else if (number > 255) return null;
		}
		ipv4 = pop(numbers);
		for (index = 0; index < numbers.length; index++) ipv4 += numbers[index] * pow(256, 3 - index);
		return ipv4;
	};
	var parseIPv6 = function(input) {
		var address = [
			0,
			0,
			0,
			0,
			0,
			0,
			0,
			0
		];
		var pieceIndex = 0;
		var compress = null;
		var pointer = 0;
		var value, length, numbersSeen, ipv4Piece, number, swaps, swap;
		var chr = function() {
			return charAt(input, pointer);
		};
		if (chr() === ":") {
			if (charAt(input, 1) !== ":") return;
			pointer += 2;
			pieceIndex++;
			compress = pieceIndex;
		}
		while (chr()) {
			if (pieceIndex === 8) return;
			if (chr() === ":") {
				if (compress !== null) return;
				pointer++;
				pieceIndex++;
				compress = pieceIndex;
				continue;
			}
			value = length = 0;
			while (length < 4 && exec(HEX, chr())) {
				value = value * 16 + parseInt(chr(), 16);
				pointer++;
				length++;
			}
			if (chr() === ".") {
				if (length === 0) return;
				pointer -= length;
				if (pieceIndex > 6) return;
				numbersSeen = 0;
				while (chr()) {
					ipv4Piece = null;
					if (numbersSeen > 0) {
						if (chr() === "." && numbersSeen < 4) pointer++;
						else return;
					}
					if (!exec(DIGIT, chr())) return;
					while (exec(DIGIT, chr())) {
						number = parseInt(chr(), 10);
						if (ipv4Piece === null) ipv4Piece = number;
						else if (ipv4Piece === 0) return;
						else ipv4Piece = ipv4Piece * 10 + number;
						if (ipv4Piece > 255) return;
						pointer++;
					}
					address[pieceIndex] = address[pieceIndex] * 256 + ipv4Piece;
					numbersSeen++;
					if (numbersSeen === 2 || numbersSeen === 4) pieceIndex++;
				}
				if (numbersSeen !== 4) return;
				break;
			}
			if (chr() === ":") {
				pointer++;
				if (!chr()) return;
			} else if (chr()) return;
			address[pieceIndex++] = value;
		}
		if (compress !== null) {
			swaps = pieceIndex - compress;
			pieceIndex = 7;
			while (pieceIndex !== 0 && swaps > 0) {
				swap = address[pieceIndex];
				address[pieceIndex--] = address[compress + swaps - 1];
				address[compress + --swaps] = swap;
			}
		} else if (pieceIndex !== 8) return;
		return address;
	};
	var findLongestZeroSequence = function(ipv6) {
		var maxIndex = null;
		var maxLength = 1;
		var currStart = null;
		var currLength = 0;
		var index = 0;
		for (; index < 8; index++) if (ipv6[index] !== 0) {
			if (currLength > maxLength) {
				maxIndex = currStart;
				maxLength = currLength;
			}
			currStart = null;
			currLength = 0;
		} else {
			if (currStart === null) currStart = index;
			++currLength;
		}
		return currLength > maxLength ? currStart : maxIndex;
	};
	var serializeHost = function(host) {
		var result, index, compress, ignore0;
		if (typeof host == "number") {
			result = [];
			for (index = 0; index < 4; index++) {
				unshift(result, host % 256);
				host = floor(host / 256);
			}
			return join(result, ".");
		}
		if (typeof host == "object") {
			result = "";
			compress = findLongestZeroSequence(host);
			for (index = 0; index < 8; index++) {
				if (ignore0 && host[index] === 0) continue;
				if (ignore0) ignore0 = false;
				if (compress === index) {
					result += index ? ":" : "::";
					ignore0 = true;
				} else {
					result += numberToString(host[index], 16);
					if (index < 7) result += ":";
				}
			}
			return "[" + result + "]";
		}
		return host;
	};
	var C0ControlPercentEncodeSet = {};
	var queryPercentEncodeSet = assign({}, C0ControlPercentEncodeSet, {
		" ": 1,
		"\"": 1,
		"#": 1,
		"<": 1,
		">": 1
	});
	var specialQueryPercentEncodeSet = assign({}, queryPercentEncodeSet, { "'": 1 });
	var fragmentPercentEncodeSet = assign({}, C0ControlPercentEncodeSet, {
		" ": 1,
		"\"": 1,
		"<": 1,
		">": 1,
		"`": 1
	});
	var pathPercentEncodeSet = assign({}, fragmentPercentEncodeSet, {
		"#": 1,
		"?": 1,
		"{": 1,
		"}": 1,
		"^": 1
	});
	var userinfoPercentEncodeSet = assign({}, pathPercentEncodeSet, {
		"/": 1,
		":": 1,
		";": 1,
		"=": 1,
		"@": 1,
		"[": 1,
		"\\": 1,
		"]": 1,
		"^": 1,
		"|": 1
	});
	var utf8PercentEncode = function(chr, set) {
		var code = codeAt(chr, 0);
		return code >= 32 && code < 127 && !hasOwn(set, chr) ? chr : chr === "'" && hasOwn(set, chr) ? "%27" : percentEncode(chr);
	};
	var specialSchemes = {
		ftp: 21,
		file: null,
		http: 80,
		https: 443,
		ws: 80,
		wss: 443
	};
	var isWindowsDriveLetter = function(string, normalized) {
		var second;
		return string.length === 2 && exec(ALPHA, charAt(string, 0)) && ((second = charAt(string, 1)) === ":" || !normalized && second === "|");
	};
	var startsWithWindowsDriveLetter = function(string) {
		var third;
		return string.length > 1 && isWindowsDriveLetter(stringSlice(string, 0, 2)) && (string.length === 2 || (third = charAt(string, 2)) === "/" || third === "\\" || third === "?" || third === "#");
	};
	var isSingleDot = function(segment) {
		return segment === "." || toLowerCase(segment) === "%2e";
	};
	var isDoubleDot = function(segment) {
		segment = toLowerCase(segment);
		return segment === ".." || segment === "%2e." || segment === ".%2e" || segment === "%2e%2e";
	};
	var SCHEME_START = {};
	var SCHEME = {};
	var NO_SCHEME = {};
	var SPECIAL_RELATIVE_OR_AUTHORITY = {};
	var PATH_OR_AUTHORITY = {};
	var RELATIVE = {};
	var RELATIVE_SLASH = {};
	var SPECIAL_AUTHORITY_SLASHES = {};
	var SPECIAL_AUTHORITY_IGNORE_SLASHES = {};
	var AUTHORITY = {};
	var HOST = {};
	var HOSTNAME = {};
	var PORT = {};
	var FILE = {};
	var FILE_SLASH = {};
	var FILE_HOST = {};
	var PATH_START = {};
	var PATH = {};
	var CANNOT_BE_A_BASE_URL_PATH = {};
	var QUERY = {};
	var FRAGMENT = {};
	var URLState = function(url, parseOnly, base) {
		var urlString = $toString(url);
		var baseState, failure, searchParams;
		if (parseOnly) {
			failure = this.parse(urlString);
			if (failure) throw new TypeError(failure);
			this.searchParams = null;
		} else {
			if (base !== void 0) baseState = new URLState(base, true);
			failure = this.parse(urlString, null, baseState);
			if (failure) throw new TypeError(failure);
			searchParams = new URLSearchParamsState();
			searchParams.bindURL(this);
			this.searchParams = searchParams;
		}
	};
	URLState.prototype = {
		type: "URL",
		parse: function(input, stateOverride, base) {
			var url = this;
			var state = stateOverride || SCHEME_START;
			var pointer = 0;
			var buffer = "";
			var seenAt = false;
			var seenBracket = false;
			var seenPasswordToken = false;
			var codePoints, chr, bufferCodePoints, failure;
			input = toUSVString(input);
			if (!stateOverride) {
				url.scheme = "";
				url.username = "";
				url.password = "";
				url.host = null;
				url.port = null;
				url.path = [];
				url.query = null;
				url.fragment = null;
				url.cannotBeABaseURL = false;
				input = replace(input, LEADING_C0_CONTROL_OR_SPACE, "");
				input = replace(input, TRAILING_C0_CONTROL_OR_SPACE, "$1");
			}
			input = replace(input, TAB_AND_NEW_LINE, "");
			codePoints = stringToCodePoints(input);
			while (pointer <= codePoints.length) {
				chr = codePoints[pointer];
				switch (state) {
					case SCHEME_START:
						if (chr && exec(ALPHA, chr)) {
							buffer += toLowerCase(chr);
							state = SCHEME;
						} else if (!stateOverride) {
							state = NO_SCHEME;
							continue;
						} else return INVALID_SCHEME;
						break;
					case SCHEME:
						if (chr && exec(ALPHANUMERIC_PLUS_MINUS_DOT, chr)) buffer += toLowerCase(chr);
						else if (chr === ":") {
							if (stateOverride && (url.isSpecial() !== hasOwn(specialSchemes, buffer) || buffer === "file" && (url.includesCredentials() || url.port !== null) || url.scheme === "file" && url.host === "")) return;
							url.scheme = buffer;
							if (stateOverride) {
								if (url.isSpecial() && specialSchemes[url.scheme] === url.port) url.port = null;
								return;
							}
							buffer = "";
							if (url.scheme === "file") state = FILE;
							else if (url.isSpecial() && base && base.scheme === url.scheme) state = SPECIAL_RELATIVE_OR_AUTHORITY;
							else if (url.isSpecial()) state = SPECIAL_AUTHORITY_SLASHES;
							else if (codePoints[pointer + 1] === "/") {
								state = PATH_OR_AUTHORITY;
								pointer++;
							} else {
								url.cannotBeABaseURL = true;
								push(url.path, "");
								state = CANNOT_BE_A_BASE_URL_PATH;
							}
						} else if (!stateOverride) {
							buffer = "";
							state = NO_SCHEME;
							pointer = 0;
							continue;
						} else return INVALID_SCHEME;
						break;
					case NO_SCHEME:
						if (!base || base.cannotBeABaseURL && chr !== "#") return INVALID_SCHEME;
						if (base.cannotBeABaseURL && chr === "#") {
							url.scheme = base.scheme;
							url.path = arraySlice(base.path);
							url.query = base.query;
							url.fragment = "";
							url.cannotBeABaseURL = true;
							state = FRAGMENT;
							break;
						}
						state = base.scheme === "file" ? FILE : RELATIVE;
						continue;
					case SPECIAL_RELATIVE_OR_AUTHORITY:
						if (chr === "/" && codePoints[pointer + 1] === "/") {
							state = SPECIAL_AUTHORITY_IGNORE_SLASHES;
							pointer++;
						} else {
							state = RELATIVE;
							continue;
						}
						break;
					case PATH_OR_AUTHORITY:
						if (chr === "/") {
							state = AUTHORITY;
							break;
						}
						state = PATH;
						continue;
					case RELATIVE:
						url.scheme = base.scheme;
						if (chr === EOF) {
							url.username = base.username;
							url.password = base.password;
							url.host = base.host;
							url.port = base.port;
							url.path = arraySlice(base.path);
							url.query = base.query;
						} else if (chr === "/" || chr === "\\" && url.isSpecial()) state = RELATIVE_SLASH;
						else if (chr === "?") {
							url.username = base.username;
							url.password = base.password;
							url.host = base.host;
							url.port = base.port;
							url.path = arraySlice(base.path);
							url.query = "";
							state = QUERY;
						} else if (chr === "#") {
							url.username = base.username;
							url.password = base.password;
							url.host = base.host;
							url.port = base.port;
							url.path = arraySlice(base.path);
							url.query = base.query;
							url.fragment = "";
							state = FRAGMENT;
						} else {
							url.username = base.username;
							url.password = base.password;
							url.host = base.host;
							url.port = base.port;
							url.path = arraySlice(base.path);
							if (url.path.length) url.path.length--;
							state = PATH;
							continue;
						}
						break;
					case RELATIVE_SLASH:
						if (url.isSpecial() && (chr === "/" || chr === "\\")) state = SPECIAL_AUTHORITY_IGNORE_SLASHES;
						else if (chr === "/") state = AUTHORITY;
						else {
							url.username = base.username;
							url.password = base.password;
							url.host = base.host;
							url.port = base.port;
							state = PATH;
							continue;
						}
						break;
					case SPECIAL_AUTHORITY_SLASHES:
						state = SPECIAL_AUTHORITY_IGNORE_SLASHES;
						if (chr !== "/" || codePoints[pointer + 1] !== "/") continue;
						pointer++;
						break;
					case SPECIAL_AUTHORITY_IGNORE_SLASHES:
						if (chr !== "/" && chr !== "\\") {
							state = AUTHORITY;
							continue;
						}
						break;
					case AUTHORITY:
						if (chr === "@") {
							if (seenAt) buffer = "%40" + buffer;
							seenAt = true;
							bufferCodePoints = stringToCodePoints(buffer);
							for (var i = 0; i < bufferCodePoints.length; i++) {
								var codePoint = bufferCodePoints[i];
								if (codePoint === ":" && !seenPasswordToken) {
									seenPasswordToken = true;
									continue;
								}
								var encodedCodePoints = utf8PercentEncode(codePoint, userinfoPercentEncodeSet);
								if (seenPasswordToken) url.password += encodedCodePoints;
								else url.username += encodedCodePoints;
							}
							buffer = "";
						} else if (chr === EOF || chr === "/" || chr === "?" || chr === "#" || chr === "\\" && url.isSpecial()) {
							if (seenAt && buffer === "") return INVALID_AUTHORITY;
							pointer -= stringToCodePoints(buffer).length + 1;
							buffer = "";
							state = HOST;
						} else buffer += chr;
						break;
					case HOST:
					case HOSTNAME:
						if (stateOverride && url.scheme === "file") {
							state = FILE_HOST;
							continue;
						}
						if (chr === ":" && !seenBracket) {
							if (buffer === "") return INVALID_HOST;
							if (stateOverride === HOSTNAME) return;
							failure = url.parseHost(buffer);
							if (failure) return failure;
							buffer = "";
							state = PORT;
						} else if (chr === EOF || chr === "/" || chr === "?" || chr === "#" || chr === "\\" && url.isSpecial()) {
							if (url.isSpecial() && buffer === "") return INVALID_HOST;
							if (stateOverride && buffer === "" && (url.includesCredentials() || url.port !== null)) return;
							failure = url.parseHost(buffer);
							if (failure) return failure;
							buffer = "";
							state = PATH_START;
							if (stateOverride) return;
							continue;
						} else {
							if (chr === "[") seenBracket = true;
							else if (chr === "]") seenBracket = false;
							buffer += chr;
						}
						break;
					case PORT:
						if (exec(DIGIT, chr)) buffer += chr;
						else if (chr === EOF || chr === "/" || chr === "?" || chr === "#" || chr === "\\" && url.isSpecial() || stateOverride) {
							if (buffer !== "") {
								var port = parseInt(buffer, 10);
								if (port > 65535) return INVALID_PORT;
								url.port = url.isSpecial() && port === specialSchemes[url.scheme] ? null : port;
								buffer = "";
							}
							if (stateOverride) return;
							state = PATH_START;
							continue;
						} else return INVALID_PORT;
						break;
					case FILE:
						url.scheme = "file";
						url.host = "";
						if (chr === "/" || chr === "\\") state = FILE_SLASH;
						else if (base && base.scheme === "file") switch (chr) {
							case EOF:
								url.host = base.host;
								url.path = arraySlice(base.path);
								url.query = base.query;
								break;
							case "?":
								url.host = base.host;
								url.path = arraySlice(base.path);
								url.query = "";
								state = QUERY;
								break;
							case "#":
								url.host = base.host;
								url.path = arraySlice(base.path);
								url.query = base.query;
								url.fragment = "";
								state = FRAGMENT;
								break;
							default:
								url.host = base.host;
								if (!startsWithWindowsDriveLetter(join(arraySlice(codePoints, pointer), ""))) {
									url.path = arraySlice(base.path);
									url.shortenPath();
								}
								state = PATH;
								continue;
						}
						else {
							state = PATH;
							continue;
						}
						break;
					case FILE_SLASH:
						if (chr === "/" || chr === "\\") {
							state = FILE_HOST;
							break;
						}
						if (base && base.scheme === "file") {
							url.host = base.host;
							if (!startsWithWindowsDriveLetter(join(arraySlice(codePoints, pointer), "")) && isWindowsDriveLetter(base.path[0], true)) push(url.path, base.path[0]);
						}
						state = PATH;
						continue;
					case FILE_HOST:
						if (chr === EOF || chr === "/" || chr === "\\" || chr === "?" || chr === "#") {
							if (!stateOverride && isWindowsDriveLetter(buffer)) state = PATH;
							else if (buffer === "") {
								url.host = "";
								if (stateOverride) return;
								state = PATH_START;
							} else {
								failure = url.parseHost(buffer);
								if (failure) return failure;
								if (url.host === "localhost") url.host = "";
								if (stateOverride) return;
								buffer = "";
								state = PATH_START;
							}
							continue;
						}
						buffer += chr;
						break;
					case PATH_START:
						if (url.isSpecial()) {
							state = PATH;
							if (chr !== "/" && chr !== "\\") continue;
						} else if (!stateOverride && chr === "?") {
							url.query = "";
							state = QUERY;
						} else if (!stateOverride && chr === "#") {
							url.fragment = "";
							state = FRAGMENT;
						} else if (chr !== EOF) {
							state = PATH;
							if (chr !== "/") continue;
						} else if (stateOverride && url.host === null) push(url.path, "");
						break;
					case PATH:
						if (chr === EOF || chr === "/" || chr === "\\" && url.isSpecial() || !stateOverride && (chr === "?" || chr === "#")) {
							if (isDoubleDot(buffer)) {
								url.shortenPath();
								if (chr !== "/" && !(chr === "\\" && url.isSpecial())) push(url.path, "");
							} else if (isSingleDot(buffer)) {
								if (chr !== "/" && !(chr === "\\" && url.isSpecial())) push(url.path, "");
							} else {
								if (url.scheme === "file" && !url.path.length && isWindowsDriveLetter(buffer)) buffer = charAt(buffer, 0) + ":";
								push(url.path, buffer);
							}
							buffer = "";
							if (chr === "?") {
								url.query = "";
								state = QUERY;
							} else if (chr === "#") {
								url.fragment = "";
								state = FRAGMENT;
							}
						} else buffer += utf8PercentEncode(chr, pathPercentEncodeSet);
						break;
					case CANNOT_BE_A_BASE_URL_PATH:
						if (chr === "?") {
							url.query = "";
							state = QUERY;
						} else if (chr === "#") {
							url.fragment = "";
							state = FRAGMENT;
						} else if (chr !== EOF) {
							if (chr === " ") url.path[0] += codePoints[pointer + 1] === "?" || codePoints[pointer + 1] === "#" ? "%20" : " ";
							else url.path[0] += utf8PercentEncode(chr, C0ControlPercentEncodeSet);
						}
						break;
					case QUERY:
						if (!stateOverride && chr === "#") {
							url.fragment = "";
							state = FRAGMENT;
						} else if (chr !== EOF) url.query += utf8PercentEncode(chr, url.isSpecial() ? specialQueryPercentEncodeSet : queryPercentEncodeSet);
						break;
					case FRAGMENT: if (chr !== EOF) url.fragment += utf8PercentEncode(chr, fragmentPercentEncodeSet);
				}
				pointer++;
			}
		},
		parseHost: function(input) {
			var result, codePoints, index;
			if (charAt(input, 0) === "[") {
				if (charAt(input, input.length - 1) !== "]") return INVALID_HOST;
				result = parseIPv6(stringSlice(input, 1, -1));
				if (!result) return INVALID_HOST;
				this.host = result;
			} else if (!this.isSpecial()) {
				if (exec(FORBIDDEN_HOST_CODE_POINT, input)) return INVALID_HOST;
				result = "";
				codePoints = stringToCodePoints(input);
				for (index = 0; index < codePoints.length; index++) result += utf8PercentEncode(codePoints[index], C0ControlPercentEncodeSet);
				this.host = result;
			} else {
				input = domainToASCII(percentDecode(input));
				if (input === null || exec(FORBIDDEN_DOMAIN_CODE_POINT, input)) return INVALID_HOST;
				if (endsInNumber(input)) {
					result = parseIPv4(input);
					if (result === null) return INVALID_HOST;
					this.host = result;
				} else this.host = input;
			}
		},
		cannotHaveUsernamePasswordPort: function() {
			return this.host === null || this.host === "" || this.cannotBeABaseURL || this.scheme === "file";
		},
		includesCredentials: function() {
			return this.username !== "" || this.password !== "";
		},
		isSpecial: function() {
			return hasOwn(specialSchemes, this.scheme);
		},
		shortenPath: function() {
			var path = this.path;
			var pathSize = path.length;
			if (pathSize && (this.scheme !== "file" || pathSize !== 1 || !isWindowsDriveLetter(path[0], true))) path.length--;
		},
		serialize: function() {
			var url = this;
			var scheme = url.scheme;
			var username = url.username;
			var password = url.password;
			var host = url.host;
			var port = url.port;
			var path = url.path;
			var query = url.query;
			var fragment = url.fragment;
			var output = scheme + ":";
			if (host !== null) {
				output += "//";
				if (url.includesCredentials()) output += username + (password ? ":" + password : "") + "@";
				output += serializeHost(host);
				if (port !== null) output += ":" + port;
			}
			if (host === null && !url.cannotBeABaseURL && path.length > 1 && path[0] === "") output += "/.";
			output += url.cannotBeABaseURL ? path[0] : path.length ? "/" + join(path, "/") : "";
			if (query !== null) output += "?" + query;
			if (fragment !== null) output += "#" + fragment;
			return output;
		},
		setHref: function(href) {
			var state = new URLState(href, true);
			state.searchParams = this.searchParams;
			assign(this, state);
			this.searchParams.update();
		},
		getOrigin: function() {
			var scheme = this.scheme;
			var port = this.port;
			if (scheme === "blob") try {
				var pathURL = new URLState(this.getPathname(), true);
				var $scheme = pathURL.scheme;
				return $scheme === "http" || $scheme === "https" || $scheme === "file" ? pathURL.getOrigin() : "null";
			} catch (error) {
				return "null";
			}
			if (scheme === "file" || !this.isSpecial()) return "null";
			return scheme + "://" + serializeHost(this.host) + (port !== null ? ":" + port : "");
		},
		getProtocol: function() {
			return this.scheme + ":";
		},
		setProtocol: function(protocol) {
			this.parse($toString(protocol) + ":", SCHEME_START);
		},
		getUsername: function() {
			return this.username;
		},
		setUsername: function(username) {
			var codePoints = stringToCodePoints($toString(username));
			if (this.cannotHaveUsernamePasswordPort()) return;
			this.username = "";
			for (var i = 0; i < codePoints.length; i++) this.username += utf8PercentEncode(codePoints[i], userinfoPercentEncodeSet);
		},
		getPassword: function() {
			return this.password;
		},
		setPassword: function(password) {
			var codePoints = stringToCodePoints($toString(password));
			if (this.cannotHaveUsernamePasswordPort()) return;
			this.password = "";
			for (var i = 0; i < codePoints.length; i++) this.password += utf8PercentEncode(codePoints[i], userinfoPercentEncodeSet);
		},
		getHost: function() {
			var host = this.host;
			var port = this.port;
			return host === null ? "" : port === null ? serializeHost(host) : serializeHost(host) + ":" + port;
		},
		setHost: function(host) {
			if (this.cannotBeABaseURL) return;
			this.parse(host, HOST);
		},
		getHostname: function() {
			var host = this.host;
			return host === null ? "" : serializeHost(host);
		},
		setHostname: function(hostname) {
			if (this.cannotBeABaseURL) return;
			this.parse(hostname, HOSTNAME);
		},
		getPort: function() {
			var port = this.port;
			return port === null ? "" : $toString(port);
		},
		setPort: function(port) {
			if (this.cannotHaveUsernamePasswordPort()) return;
			port = $toString(port);
			if (port === "") this.port = null;
			else this.parse(port, PORT);
		},
		getPathname: function() {
			var path = this.path;
			return this.cannotBeABaseURL ? path[0] : path.length ? "/" + join(path, "/") : "";
		},
		setPathname: function(pathname) {
			if (this.cannotBeABaseURL) return;
			this.path = [];
			this.parse(pathname, PATH_START);
		},
		getSearch: function() {
			var query = this.query;
			return query ? "?" + query : "";
		},
		setSearch: function(search) {
			search = $toString(search);
			if (search === "") this.query = null;
			else {
				if (charAt(search, 0) === "?") search = stringSlice(search, 1);
				this.query = "";
				this.parse(search, QUERY);
			}
			this.searchParams.update();
		},
		getSearchParams: function() {
			return this.searchParams.getFacade();
		},
		getHash: function() {
			var fragment = this.fragment;
			return fragment ? "#" + fragment : "";
		},
		setHash: function(hash) {
			hash = $toString(hash);
			if (hash === "") {
				this.fragment = null;
				return;
			}
			if (charAt(hash, 0) === "#") hash = stringSlice(hash, 1);
			this.fragment = "";
			this.parse(hash, FRAGMENT);
		},
		update: function() {
			this.query = this.searchParams.serialize() || null;
			this.sync();
			if (!DESCRIPTORS) {
				this.facade.href = this.serialize();
				this.facade.search = this.getSearch();
			}
		},
		sync: function() {
			if (nativeSetHref) try {
				nativeSetHref(this.facade, this.serialize());
			} catch (error) {
				nativeSetHref(this.facade, NATIVE_FALLBACK);
			}
		}
	};
	var URLConstructor = function URL(url) {
		var that = anInstance(this, URLPrototype);
		var state = new URLState(url, false, validateArgumentsLength(arguments.length, 1) > 1 ? arguments[1] : void 0);
		if (nativeSetHref) that = setPrototypeOf(new NativeURL(NATIVE_FALLBACK), getPrototypeOf(that));
		setInternalState(that, state);
		state.sync();
		if (!DESCRIPTORS) {
			that.href = state.serialize();
			that.origin = state.getOrigin();
			that.protocol = state.getProtocol();
			that.username = state.getUsername();
			that.password = state.getPassword();
			that.host = state.getHost();
			that.hostname = state.getHostname();
			that.port = state.getPort();
			that.pathname = state.getPathname();
			that.search = state.getSearch();
			that.searchParams = state.getSearchParams();
			that.hash = state.getHash();
		}
		return that;
	};
	var URLPrototype = URLConstructor.prototype;
	if (nativeSetHref) setPrototypeOf(URLPrototype, NativeURLPrototype);
	var accessorDescriptor = function(getter, setter) {
		return {
			get: function() {
				return getInternalURLState(this)[getter]();
			},
			set: setter && function(value) {
				var state = getInternalURLState(this);
				state[setter]($toString(value));
				state.sync();
			},
			configurable: true,
			enumerable: true
		};
	};
	if (DESCRIPTORS) {
		defineBuiltInAccessor(URLPrototype, "href", accessorDescriptor("serialize", "setHref"));
		defineBuiltInAccessor(URLPrototype, "origin", accessorDescriptor("getOrigin"));
		defineBuiltInAccessor(URLPrototype, "protocol", accessorDescriptor("getProtocol", "setProtocol"));
		defineBuiltInAccessor(URLPrototype, "username", accessorDescriptor("getUsername", "setUsername"));
		defineBuiltInAccessor(URLPrototype, "password", accessorDescriptor("getPassword", "setPassword"));
		defineBuiltInAccessor(URLPrototype, "host", accessorDescriptor("getHost", "setHost"));
		defineBuiltInAccessor(URLPrototype, "hostname", accessorDescriptor("getHostname", "setHostname"));
		defineBuiltInAccessor(URLPrototype, "port", accessorDescriptor("getPort", "setPort"));
		defineBuiltInAccessor(URLPrototype, "pathname", accessorDescriptor("getPathname", "setPathname"));
		defineBuiltInAccessor(URLPrototype, "search", accessorDescriptor("getSearch", "setSearch"));
		defineBuiltInAccessor(URLPrototype, "searchParams", accessorDescriptor("getSearchParams"));
		defineBuiltInAccessor(URLPrototype, "hash", accessorDescriptor("getHash", "setHash"));
	}
	defineBuiltIn(URLPrototype, "toJSON", function toJSON() {
		return getInternalURLState(this).serialize();
	}, { enumerable: true });
	defineBuiltIn(URLPrototype, "toString", function toString() {
		return getInternalURLState(this).serialize();
	}, { enumerable: true });
	if (NativeURL) {
		var nativeCreateObjectURL = NativeURL.createObjectURL;
		var nativeRevokeObjectURL = NativeURL.revokeObjectURL;
		if (nativeCreateObjectURL) defineBuiltIn(URLConstructor, "createObjectURL", bind(nativeCreateObjectURL, NativeURL), { enumerable: true });
		if (nativeRevokeObjectURL) defineBuiltIn(URLConstructor, "revokeObjectURL", bind(nativeRevokeObjectURL, NativeURL), { enumerable: true });
	}
	setToStringTag(URLConstructor, "URL");
	$({
		global: true,
		constructor: true,
		wrap: true,
		arity: 1,
		forced: !USE_NATIVE_URL,
		sham: !DESCRIPTORS
	}, { URL: URLConstructor });
}));
// node_modules/core-js-pure/modules/web.url.js
var require_web_url = /* @__PURE__ */ __commonJSMin((() => {
	require_web_url_constructor();
}));
// node_modules/core-js-pure/modules/web.url.can-parse.js
var require_web_url_can_parse = /* @__PURE__ */ __commonJSMin((() => {
	var $ = require_export();
	var getBuiltIn = require_get_built_in();
	var fails = require_fails();
	var validateArgumentsLength = require_validate_arguments_length();
	var toString = require_to_string();
	var USE_NATIVE_URL = require_url_constructor_detection();
	var URL = getBuiltIn("URL");
	var THROWS_WITHOUT_ARGUMENTS = USE_NATIVE_URL && fails(function() {
		URL.canParse();
	});
	var WRONG_ARITY = fails(function() {
		return URL.canParse.length !== 1;
	});
	var NON_ENUMERABLE = USE_NATIVE_URL && !URL.propertyIsEnumerable("canParse");
	$({
		target: "URL",
		stat: true,
		enumerable: true,
		forced: !THROWS_WITHOUT_ARGUMENTS || WRONG_ARITY || NON_ENUMERABLE
	}, { canParse: function canParse(url) {
		var length = validateArgumentsLength(arguments.length, 1);
		var urlString = toString(url);
		var base = length < 2 || arguments[1] === void 0 ? void 0 : toString(arguments[1]);
		try {
			return !!new URL(urlString, base);
		} catch (error) {
			return false;
		}
	} });
}));
// node_modules/core-js-pure/modules/web.url.parse.js
var require_web_url_parse = /* @__PURE__ */ __commonJSMin((() => {
	var $ = require_export();
	var getBuiltIn = require_get_built_in();
	var fails = require_fails();
	var validateArgumentsLength = require_validate_arguments_length();
	var toString = require_to_string();
	var USE_NATIVE_URL = require_url_constructor_detection();
	var URL = getBuiltIn("URL");
	var nativeParse = getBuiltIn("URL", "parse");
	$({
		target: "URL",
		stat: true,
		enumerable: true,
		forced: !USE_NATIVE_URL || !URL.propertyIsEnumerable("parse") || fails(function() {
			return nativeParse("https://example.com/").href !== "https://example.com/";
		})
	}, { parse: function parse(url) {
		var length = validateArgumentsLength(arguments.length, 1);
		var urlString = toString(url);
		var base = length < 2 || arguments[1] === void 0 ? void 0 : toString(arguments[1]);
		try {
			return new URL(urlString, base);
		} catch (error) {
			return null;
		}
	} });
}));
// node_modules/core-js-pure/modules/web.url.to-json.js
var require_web_url_to_json = /* @__PURE__ */ __commonJSMin((() => {}));
// node_modules/core-js-pure/web/url.js
var require_url$2 = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var URLSearchParams = require_url_search_params$2();
	require_web_url();
	require_web_url_can_parse();
	require_web_url_parse();
	require_web_url_to_json();
	var path = require_path();
	module.exports = URLSearchParams && path.URL;
}));
// node_modules/core-js-pure/stable/url/index.js
var require_url$1 = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = require_url$2();
}));
// node_modules/core-js-pure/actual/url/index.js
var require_url = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = require_url$1();
}));
// node_modules/core-js-pure/internals/dom-iterables.js
var require_dom_iterables = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = {
		AudioTrackList: 0,
		CSSRuleList: 0,
		CSSStyleDeclaration: 0,
		CSSValueList: 0,
		ClientRectList: 0,
		DOMRectList: 0,
		DOMStringList: 0,
		DOMTokenList: 1,
		DataTransferItemList: 0,
		FileList: 0,
		HTMLAllCollection: 0,
		HTMLCollection: 0,
		HTMLFormElement: 0,
		HTMLSelectElement: 0,
		MediaList: 0,
		MimeTypeArray: 0,
		NamedNodeMap: 0,
		NodeList: 1,
		PaintRequestList: 0,
		Plugin: 0,
		PluginArray: 0,
		SVGLengthList: 0,
		SVGNumberList: 0,
		SVGPathSegList: 0,
		SVGPointList: 0,
		SVGStringList: 0,
		SVGTransformList: 0,
		SourceBufferList: 0,
		StyleSheetList: 0,
		TextTrackCueList: 0,
		TextTrackList: 0,
		TouchList: 0,
		VideoTrackList: 0
	};
}));
// node_modules/core-js-pure/modules/web.dom-collections.iterator.js
var require_web_dom_collections_iterator = /* @__PURE__ */ __commonJSMin((() => {
	require_es_array_iterator();
	var DOMIterables = require_dom_iterables();
	var globalThis = require_global_this();
	var setToStringTag = require_set_to_string_tag();
	var Iterators = require_iterators();
	for (var COLLECTION_NAME in DOMIterables) {
		setToStringTag(globalThis[COLLECTION_NAME], COLLECTION_NAME);
		Iterators[COLLECTION_NAME] = Iterators.Array;
	}
}));
// node_modules/core-js-pure/stable/url-search-params/index.js
var require_url_search_params$1 = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	var parent = require_url_search_params$2();
	require_web_dom_collections_iterator();
	module.exports = parent;
}));
// node_modules/core-js-pure/actual/url-search-params/index.js
var require_url_search_params = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	module.exports = require_url_search_params$1();
}));
// node_modules/svelterust/src/runtime/server/polyfills.js
var import_url = /* @__PURE__ */ __toESM(require_url(), 1);
var import_url_search_params = /* @__PURE__ */ __toESM(require_url_search_params(), 1);
/** @type {any} */
var g$1 = globalThis;
var host$2 = g$1.__svelterust_host;
g$1.process ??= { env: {} };
try {
	Object.defineProperty(g$1.process, "versions", {
		value: {
			...g$1.process.versions ?? {},
			webcontainer: "svelterust"
		},
		configurable: true
	});
} catch {
	g$1.process.versions = {
		...g$1.process.versions ?? {},
		webcontainer: "svelterust"
	};
}
g$1.__svelterust_assets_root ??= "";
g$1.__svelterust_asset_url = (file) => {
	const url = () => `${g$1.__svelterust_assets_root}/${file}`;
	return {
		toString: url,
		valueOf: url,
		toJSON: url,
		[Symbol.toPrimitive]: url
	};
};
if (typeof g$1.URL === "undefined") g$1.URL = import_url.default;
else {
	const NativeURL = g$1.URL;
	g$1.URL = class URL extends NativeURL {
		/** @param {any} url @param {any} [base] */
		constructor(url, base) {
			super(typeof url === "object" && url !== null ? String(url) : url, base !== void 0 && typeof base !== "string" ? String(base) : base);
		}
	};
}
if (typeof g$1.URLSearchParams === "undefined") g$1.URLSearchParams = import_url_search_params.default;
if (typeof g$1.queueMicrotask === "undefined") g$1.queueMicrotask = (fn) => Promise.resolve().then(fn);
var format = (args) => args.map((a) => {
	if (typeof a === "string") return a;
	if (a instanceof Error) return `${a.name}: ${a.message}\n${a.stack ?? ""}`;
	try {
		return JSON.stringify(a);
	} catch {
		return String(a);
	}
}).join(" ");
g$1.console = {
	log: (...a) => host$2.log("info", format(a)),
	info: (...a) => host$2.log("info", format(a)),
	debug: (...a) => host$2.log("debug", format(a)),
	warn: (...a) => host$2.log("warn", format(a)),
	error: (...a) => host$2.log("error", format(a)),
	trace: (...a) => host$2.log("trace", format(a))
};
var next_timer = 1;
var cancelled = /* @__PURE__ */ new Set();
g$1.setTimeout = (fn, ms = 0, ...args) => {
	const id = next_timer++;
	host$2.sleep(Math.max(0, ms | 0)).then(() => {
		if (cancelled.delete(id)) return;
		fn(...args);
	});
	return id;
};
g$1.clearTimeout = (id) => {
	if (id) cancelled.add(id);
};
g$1.setInterval = () => {
	throw new Error("setInterval is not available during server rendering");
};
g$1.clearInterval = g$1.clearTimeout;
var B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/** @param {Uint8Array} bytes */
function bytes_to_base64(bytes) {
	let out = "";
	let i = 0;
	for (; i + 2 < bytes.length; i += 3) {
		const n = bytes[i] << 16 | bytes[i + 1] << 8 | bytes[i + 2];
		out += B64[n >> 18] + B64[n >> 12 & 63] + B64[n >> 6 & 63] + B64[n & 63];
	}
	if (i < bytes.length) {
		const n = bytes[i] << 16 | (bytes[i + 1] ?? 0) << 8;
		out += B64[n >> 18] + B64[n >> 12 & 63] + (i + 1 < bytes.length ? B64[n >> 6 & 63] : "=") + "=";
	}
	return out;
}
/** @param {string} str */
function base64_to_bytes(str) {
	const clean = str.replace(/[^A-Za-z0-9+/]/g, "");
	const out = new Uint8Array(Math.floor(clean.length * 3 / 4));
	let o = 0;
	for (let i = 0; i < clean.length; i += 4) {
		const n = B64.indexOf(clean[i]) << 18 | B64.indexOf(clean[i + 1]) << 12 | (B64.indexOf(clean[i + 2]) & 63) << 6 | B64.indexOf(clean[i + 3]) & 63;
		out[o++] = n >> 16;
		if (i + 2 < clean.length) out[o++] = n >> 8 & 255;
		if (i + 3 < clean.length) out[o++] = n & 255;
	}
	return out.subarray(0, o);
}
if (typeof g$1.btoa === "undefined") {
	g$1.btoa = (s) => bytes_to_base64(Uint8Array.from(s, (c) => c.charCodeAt(0) & 255));
	g$1.atob = (s) => String.fromCharCode(...base64_to_bytes(s));
}
var TextEncoder$1 = class {
	get encoding() {
		return "utf-8";
	}
	/** @param {string} [str] */
	encode(str = "") {
		const out = [];
		for (const ch of str) {
			let c = ch.codePointAt(0);
			if (c >= 55296 && c <= 57343) c = 65533;
			if (c < 128) out.push(c);
			else if (c < 2048) out.push(192 | c >> 6, 128 | c & 63);
			else if (c < 65536) out.push(224 | c >> 12, 128 | c >> 6 & 63, 128 | c & 63);
			else out.push(240 | c >> 18, 128 | c >> 12 & 63, 128 | c >> 6 & 63, 128 | c & 63);
		}
		return new Uint8Array(out);
	}
};
var TextDecoder$1 = class {
	get encoding() {
		return "utf-8";
	}
	/** @param {ArrayBuffer | ArrayBufferView} [input] */
	decode(input) {
		if (!input) return "";
		const bytes = input instanceof Uint8Array ? input : ArrayBuffer.isView(input) ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength) : new Uint8Array(input);
		let out = "";
		for (let i = 0; i < bytes.length;) {
			const b = bytes[i];
			let c = 65533;
			let n = 1;
			if (b < 128) c = b;
			else if (b >= 194 && b < 224 && i + 1 < bytes.length) {
				c = (b & 31) << 6 | bytes[i + 1] & 63;
				n = 2;
			} else if (b >= 224 && b < 240 && i + 2 < bytes.length) {
				c = (b & 15) << 12 | (bytes[i + 1] & 63) << 6 | bytes[i + 2] & 63;
				n = 3;
			} else if (b >= 240 && b < 245 && i + 3 < bytes.length) {
				c = (b & 7) << 18 | (bytes[i + 1] & 63) << 12 | (bytes[i + 2] & 63) << 6 | bytes[i + 3] & 63;
				n = 4;
			}
			out += String.fromCodePoint(c);
			i += n;
		}
		return out.charCodeAt(0) === 65279 ? out.slice(1) : out;
	}
};
if (typeof g$1.TextEncoder === "undefined") g$1.TextEncoder = TextEncoder$1;
if (typeof g$1.TextDecoder === "undefined") g$1.TextDecoder = TextDecoder$1;
var Headers$1 = class Headers$1 {
	/** @type {Map<string, string>} */
	#map = /* @__PURE__ */ new Map();
	/** @param {any} [init] */
	constructor(init) {
		if (!init) return;
		if (init instanceof Headers$1) init.forEach((v, k) => this.append(k, v));
		else if (Array.isArray(init) || typeof init[Symbol.iterator] === "function") for (const [k, v] of init) this.append(k, v);
		else for (const k of Object.keys(init)) this.append(k, init[k]);
	}
	/** @param {string} k @param {string} v */
	append(k, v) {
		const key = k.toLowerCase();
		const prev = this.#map.get(key);
		this.#map.set(key, prev === void 0 ? String(v) : `${prev}, ${v}`);
	}
	/** @param {string} k @param {string} v */
	set(k, v) {
		this.#map.set(k.toLowerCase(), String(v));
	}
	/** @param {string} k */
	get(k) {
		return this.#map.get(k.toLowerCase()) ?? null;
	}
	/** @param {string} k */
	has(k) {
		return this.#map.has(k.toLowerCase());
	}
	/** @param {string} k */
	delete(k) {
		this.#map.delete(k.toLowerCase());
	}
	/** @param {(v: string, k: string, h: Headers) => void} fn */
	forEach(fn) {
		for (const [k, v] of this.entries()) fn(v, k, this);
	}
	*entries() {
		yield* [...this.#map.entries()].sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
	}
	*keys() {
		for (const [k] of this.entries()) yield k;
	}
	*values() {
		for (const [, v] of this.entries()) yield v;
	}
	[Symbol.iterator]() {
		return this.entries();
	}
};
/** @param {any} body */
function body_to_bytes(body) {
	if (body == null) return null;
	if (typeof body === "string") return new TextEncoder$1().encode(body);
	if (body instanceof Uint8Array) return body;
	if (body instanceof ArrayBuffer) return new Uint8Array(body);
	if (ArrayBuffer.isView(body)) return new Uint8Array(body.buffer, body.byteOffset, body.byteLength);
	if (body instanceof import_url_search_params.default) return new TextEncoder$1().encode(body.toString());
	if (body instanceof FormDataPolyfill) return new TextEncoder$1().encode(body.to_urlencoded());
	throw new Error("Unsupported body type during server rendering");
}
var Body = class {
	/** @type {Uint8Array | null} */
	_bytes = null;
	bodyUsed = false;
	_take() {
		if (this.bodyUsed) throw new TypeError("Body has already been consumed");
		this.bodyUsed = true;
		return this._bytes ?? /* @__PURE__ */ new Uint8Array(0);
	}
	async arrayBuffer() {
		const b = this._take();
		return b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength);
	}
	async bytes() {
		return this._take().slice();
	}
	async text() {
		return new TextDecoder$1().decode(this._take());
	}
	async json() {
		return JSON.parse(await this.text());
	}
	async formData() {
		const fd = new FormDataPolyfill();
		for (const [k, v] of new import_url_search_params.default(await this.text())) fd.append(k, v);
		return fd;
	}
	get body() {
		return this._bytes;
	}
};
var Request$1 = class Request$1 extends Body {
	/** @param {any} input @param {any} [init] */
	constructor(input, init = {}) {
		super();
		const from = input instanceof Request$1 ? input : null;
		this.url = from ? from.url : String(input);
		this.method = (init.method ?? from?.method ?? "GET").toUpperCase();
		this.headers = new Headers$1(init.headers ?? from?.headers);
		this._bytes = init.body !== void 0 ? body_to_bytes(init.body) : from?._bytes ?? null;
		this.credentials = init.credentials ?? from?.credentials ?? "same-origin";
		this.signal = init.signal ?? null;
		if (init.body instanceof import_url_search_params.default && !this.headers.has("content-type")) this.headers.set("content-type", "application/x-www-form-urlencoded;charset=UTF-8");
		if (init.body instanceof FormDataPolyfill && !this.headers.has("content-type")) this.headers.set("content-type", "application/x-www-form-urlencoded;charset=UTF-8");
	}
	clone() {
		return new Request$1(this);
	}
};
var Response$1 = class Response$1 extends Body {
	/** @param {any} [body] @param {any} [init] */
	constructor(body, init = {}) {
		super();
		this._bytes = body_to_bytes(body);
		this.status = init.status ?? 200;
		this.statusText = init.statusText ?? "";
		this.headers = new Headers$1(init.headers);
		this.url = init.url ?? "";
		this.redirected = false;
		this.type = "basic";
		if (typeof body === "string" && !this.headers.has("content-type")) this.headers.set("content-type", "text/plain;charset=UTF-8");
	}
	get ok() {
		return this.status >= 200 && this.status < 300;
	}
	clone() {
		const r = new Response$1(this._bytes, {
			status: this.status,
			statusText: this.statusText,
			headers: this.headers
		});
		r.url = this.url;
		return r;
	}
	/** @param {any} data @param {any} [init] */
	static json(data, init = {}) {
		const headers = new Headers$1(init.headers);
		if (!headers.has("content-type")) headers.set("content-type", "application/json");
		return new Response$1(JSON.stringify(data), {
			...init,
			headers
		});
	}
	/** @param {string} url @param {number} [status] */
	static redirect(url, status = 302) {
		return new Response$1(null, {
			status,
			headers: { location: url }
		});
	}
	static error() {
		return new Response$1(null, { status: 0 });
	}
};
var FormDataPolyfill = class {
	/** @type {[string, string][]} */
	#entries = [];
	/** @param {string} k @param {any} v */
	append(k, v) {
		this.#entries.push([k, String(v)]);
	}
	/** @param {string} k @param {any} v */
	set(k, v) {
		this.delete(k);
		this.append(k, v);
	}
	/** @param {string} k */
	get(k) {
		return this.#entries.find(([n]) => n === k)?.[1] ?? null;
	}
	/** @param {string} k */
	getAll(k) {
		return this.#entries.filter(([n]) => n === k).map(([, v]) => v);
	}
	/** @param {string} k */
	has(k) {
		return this.#entries.some(([n]) => n === k);
	}
	/** @param {string} k */
	delete(k) {
		this.#entries = this.#entries.filter(([n]) => n !== k);
	}
	*entries() {
		yield* this.#entries;
	}
	[Symbol.iterator]() {
		return this.entries();
	}
	to_urlencoded() {
		return new import_url_search_params.default(this.#entries).toString();
	}
};
if (typeof g$1.Headers === "undefined") g$1.Headers = Headers$1;
if (typeof g$1.Request === "undefined") g$1.Request = Request$1;
if (typeof g$1.Response === "undefined") g$1.Response = Response$1;
if (typeof g$1.FormData === "undefined") g$1.FormData = FormDataPolyfill;
if (typeof g$1.structuredClone === "undefined") g$1.structuredClone = (v) => v === void 0 ? void 0 : JSON.parse(JSON.stringify(v));
if (typeof g$1.crypto === "undefined") g$1.crypto = {
	/** @param {Uint8Array} arr */
	getRandomValues(arr) {
		const bytes = base64_to_bytes(host$2.random_bytes(arr.byteLength));
		new Uint8Array(arr.buffer, arr.byteOffset, arr.byteLength).set(bytes);
		return arr;
	},
	randomUUID() {
		const b = this.getRandomValues(/* @__PURE__ */ new Uint8Array(16));
		b[6] = b[6] & 15 | 64;
		b[8] = b[8] & 63 | 128;
		const h = [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
		return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
	}
};
// node_modules/svelte/src/constants.js
var UNINITIALIZED = Symbol("uninitialized");
// node_modules/svelte/src/escaping.js
var ATTR_REGEX = /[&"<]/g;
var CONTENT_REGEX = /[&<]/g;
/**
* @template V
* @param {V} value
* @param {boolean} [is_attr]
*/
function escape_html(value, is_attr) {
	const str = String(value ?? "");
	const pattern = is_attr ? ATTR_REGEX : CONTENT_REGEX;
	pattern.lastIndex = 0;
	let escaped = "";
	let last = 0;
	while (pattern.test(str)) {
		const i = pattern.lastIndex - 1;
		const ch = str[i];
		escaped += str.substring(last, i) + (ch === "&" ? "&amp;" : ch === "\"" ? "&quot;" : "&lt;");
		last = i + 1;
	}
	return escaped + str.substring(last);
}
// node_modules/clsx/dist/clsx.mjs
function r(e) {
	var t, f, n = "";
	if ("string" == typeof e || "number" == typeof e) n += e;
	else if ("object" == typeof e) if (Array.isArray(e)) {
		var o = e.length;
		for (t = 0; t < o; t++) e[t] && (f = r(e[t])) && (n && (n += " "), n += f);
	} else for (f in e) e[f] && (n && (n += " "), n += f);
	return n;
}
function clsx$1() {
	for (var e, t, f = 0, n = "", o = arguments.length; f < o; f++) (e = arguments[f]) && (t = r(e)) && (n && (n += " "), n += t);
	return n;
}
// node_modules/svelte/src/internal/shared/utils.js
var is_array = Array.isArray;
Array.prototype.indexOf;
Array.prototype.includes;
Array.from;
Array.prototype;
var has_own_property = Object.prototype.hasOwnProperty;
var noop = () => {};
/**
* TODO replace with Promise.withResolvers once supported widely enough
* @template [T=void]
*/
function deferred() {
	/** @type {(value: T) => void} */
	var resolve;
	/** @type {(reason: any) => void} */
	var reject;
	return {
		promise: new Promise((res, rej) => {
			resolve = res;
			reject = rej;
		}),
		resolve,
		reject
	};
}
// node_modules/svelte/src/internal/shared/attributes.js
/**
* `<div translate={false}>` should be rendered as `<div translate="no">` and _not_
* `<div translate="false">`, which is equivalent to `<div translate="yes">`. There
* may be other odd cases that need to be added to this list in future
* @type {Record<string, Map<any, string>>}
*/
var replacements = { translate: /* @__PURE__ */ new Map([[true, "yes"], [false, "no"]]) };
/**
* @template V
* @param {string} name
* @param {V} value
* @param {boolean} [is_boolean]
* @returns {string}
*/
function attr(name, value, is_boolean = false) {
	if (name === "hidden" && value !== "until-found") is_boolean = true;
	if (value == null || is_boolean && !value && value !== "") return "";
	const normalized = has_own_property.call(replacements, name) && replacements[name].get(value) || value;
	return ` ${name}${is_boolean ? `=""` : `="${escape_html(normalized, true)}"`}`;
}
/**
* Small wrapper around clsx to preserve Svelte's (weird) handling of falsy values.
* TODO Svelte 6 revisit this, and likely turn all falsy values into the empty string (what clsx also does)
* @param  {any} value
*/
function clsx(value) {
	if (typeof value === "object") return clsx$1(value);
	else return value ?? "";
}
var whitespace = [..." 	\n\r\f\xA0\v﻿"];
/**
* @param {any} value
* @param {string | null} [hash]
* @param {Record<string, boolean>} [directives]
* @returns {string | null}
*/
function to_class(value, hash, directives) {
	var classname = value == null ? "" : "" + value;
	if (hash) classname = classname ? classname + " " + hash : hash;
	if (directives) {
		for (var key of Object.keys(directives)) if (directives[key]) classname = classname ? classname + " " + key : key;
		else if (classname.length) {
			var len = key.length;
			var a = 0;
			while ((a = classname.indexOf(key, a)) >= 0) {
				var b = a + len;
				if ((a === 0 || whitespace.includes(classname[a - 1])) && (b === classname.length || whitespace.includes(classname[b]))) classname = (a === 0 ? "" : classname.substring(0, a)) + classname.substring(b + 1);
				else a = b;
			}
		}
	}
	return classname === "" ? null : classname;
}
/**
*
* @param {Record<string,any>} styles
* @param {boolean} important
*/
function append_styles(styles, important = false) {
	var separator = important ? " !important;" : ";";
	var css = "";
	for (var key of Object.keys(styles)) {
		var value = styles[key];
		if (value != null && value !== "") css += " " + key + ": " + value + separator;
	}
	return css;
}
/**
* @param {string} name
* @returns {string}
*/
function to_css_name(name) {
	if (name[0] !== "-" || name[1] !== "-") return name.toLowerCase();
	return name;
}
/**
* @param {any} value
* @param {Record<string, any> | [Record<string, any>, Record<string, any>]} [styles]
* @returns {string | null}
*/
function to_style(value, styles) {
	if (styles) {
		var new_style = "";
		/** @type {Record<string,any> | undefined} */
		var normal_styles;
		/** @type {Record<string,any> | undefined} */
		var important_styles;
		if (Array.isArray(styles)) {
			normal_styles = styles[0];
			important_styles = styles[1];
		} else normal_styles = styles;
		if (value) {
			value = String(value).replaceAll(/\/\*.*?\*\//g, "").trim();
			/** @type {boolean | '"' | "'"} */
			var in_str = false;
			var in_apo = 0;
			var in_comment = false;
			var reserved_names = [];
			if (normal_styles) reserved_names.push(...Object.keys(normal_styles).map(to_css_name));
			if (important_styles) reserved_names.push(...Object.keys(important_styles).map(to_css_name));
			var start_index = 0;
			var name_index = -1;
			const len = value.length;
			for (var i = 0; i < len; i++) {
				var c = value[i];
				if (in_comment) {
					if (c === "/" && value[i - 1] === "*") in_comment = false;
				} else if (in_str) {
					if (in_str === c) in_str = false;
				} else if (c === "/" && value[i + 1] === "*") in_comment = true;
				else if (c === "\"" || c === "'") in_str = c;
				else if (c === "(") in_apo++;
				else if (c === ")") in_apo--;
				if (!in_comment && in_str === false && in_apo === 0) {
					if (c === ":" && name_index === -1) name_index = i;
					else if (c === ";" || i === len - 1) {
						if (name_index !== -1) {
							var name = to_css_name(value.substring(start_index, name_index).trim());
							if (!reserved_names.includes(name)) {
								if (c !== ";") i++;
								var property = value.substring(start_index, i).trim();
								new_style += " " + property + ";";
							}
						}
						start_index = i + 1;
						name_index = -1;
					}
				}
			}
		}
		if (normal_styles) new_style += append_styles(normal_styles);
		if (important_styles) new_style += append_styles(important_styles, true);
		new_style = new_style.trim();
		return new_style === "" ? null : new_style;
	}
	return value == null ? null : String(value);
}
// node_modules/esm-env/browser-fallback.js
var browser_fallback_default = typeof window !== "undefined";
// node_modules/esm-env/dev-fallback.js
var node_env = globalThis.process?.env?.NODE_ENV;
var dev_fallback_default = node_env && !node_env.toLowerCase().startsWith("prod");
// node_modules/svelte/src/internal/client/constants.js
/** allow users to ignore aborted signal errors if `reason.name === 'StaleReactionError` */
var STALE_REACTION = new class StaleReactionError extends Error {
	name = "StaleReactionError";
	message = "The reaction that called `getAbortSignal()` was re-run or destroyed";
}();
globalThis.document?.contentType;
// node_modules/svelte/src/internal/flags/index.js
/** True if experimental.async=true */
var async_mode_flag = false;
// node_modules/svelte/src/internal/server/hydration.js
var BLOCK_OPEN = `<!--[-->`;
var BLOCK_CLOSE = `<!--]-->`;
var EMPTY_COMMENT = `<!---->`;
// node_modules/svelte/src/utils.js
/**
* Attributes that are boolean, i.e. they are present or not present.
*/
var DOM_BOOLEAN_ATTRIBUTES = [
	"allowfullscreen",
	"async",
	"autofocus",
	"autoplay",
	"checked",
	"controls",
	"default",
	"disabled",
	"formnovalidate",
	"indeterminate",
	"inert",
	"ismap",
	"loop",
	"multiple",
	"muted",
	"nomodule",
	"novalidate",
	"open",
	"playsinline",
	"readonly",
	"required",
	"reversed",
	"seamless",
	"selected",
	"webkitdirectory",
	"defer",
	"disablepictureinpicture",
	"disableremoteplayback"
];
/**
* Returns `true` if `name` is a boolean attribute
* @param {string} name
*/
function is_boolean_attribute(name) {
	return DOM_BOOLEAN_ATTRIBUTES.includes(name);
}
[...DOM_BOOLEAN_ATTRIBUTES];
// node_modules/svelte/src/internal/server/errors.js
/**
* The node API `AsyncLocalStorage` is not available, but is required to use async server rendering.
* @returns {never}
*/
function async_local_storage_unavailable() {
	const error = /* @__PURE__ */ new Error(`async_local_storage_unavailable\nThe node API \`AsyncLocalStorage\` is not available, but is required to use async server rendering.\nhttps://svelte.dev/e/async_local_storage_unavailable`);
	error.name = "Svelte error";
	throw error;
}
/**
* Encountered asynchronous work while rendering synchronously.
* @returns {never}
*/
function await_invalid() {
	const error = /* @__PURE__ */ new Error(`await_invalid\nEncountered asynchronous work while rendering synchronously.\nhttps://svelte.dev/e/await_invalid`);
	error.name = "Svelte error";
	throw error;
}
/**
* The `html` property of server render results has been deprecated. Use `body` instead.
* @returns {never}
*/
function html_deprecated() {
	const error = /* @__PURE__ */ new Error(`html_deprecated\nThe \`html\` property of server render results has been deprecated. Use \`body\` instead.\nhttps://svelte.dev/e/html_deprecated`);
	error.name = "Svelte error";
	throw error;
}
/**
* `csp.nonce` was set while `csp.hash` was `true`. These options cannot be used simultaneously.
* @returns {never}
*/
function invalid_csp() {
	const error = /* @__PURE__ */ new Error(`invalid_csp\n\`csp.nonce\` was set while \`csp.hash\` was \`true\`. These options cannot be used simultaneously.\nhttps://svelte.dev/e/invalid_csp`);
	error.name = "Svelte error";
	throw error;
}
/**
* The `idPrefix` option cannot include `--`.
* @returns {never}
*/
function invalid_id_prefix() {
	const error = /* @__PURE__ */ new Error(`invalid_id_prefix\nThe \`idPrefix\` option cannot include \`--\`.\nhttps://svelte.dev/e/invalid_id_prefix`);
	error.name = "Svelte error";
	throw error;
}
/**
* Could not resolve `render` context.
* @returns {never}
*/
function server_context_required() {
	const error = /* @__PURE__ */ new Error(`server_context_required\nCould not resolve \`render\` context.\nhttps://svelte.dev/e/server_context_required`);
	error.name = "Svelte error";
	throw error;
}
// node_modules/svelte/src/internal/server/context.js
/** @import { SSRContext } from '#server' */
/** @type {SSRContext | null} */
var ssr_context = null;
/** @param {SSRContext | null} v */
function set_ssr_context(v) {
	ssr_context = v;
}
/**
* @param {Function} [fn]
*/
function push(fn) {
	ssr_context = {
		p: ssr_context,
		c: null,
		r: null,
		i: false
	};
	if (dev_fallback_default) {
		ssr_context.function = fn;
		ssr_context.element = ssr_context.p?.element;
	}
}
function pop() {
	ssr_context = ssr_context.p;
}
// node_modules/svelte/src/internal/server/warnings.js
var bold = "font-weight: bold";
var normal = "font-weight: normal";
/**
* A `hydratable` value with key `%key%` was created, but at least part of it was not used during the render.
* 
* The `hydratable` was initialized in:
* %stack%
* @param {string} key
* @param {string} stack
*/
function unresolved_hydratable(key, stack) {
	if (dev_fallback_default) console.warn(`%c[svelte] unresolved_hydratable\n%cA \`hydratable\` value with key \`${key}\` was created, but at least part of it was not used during the render.

The \`hydratable\` was initialized in:
${stack}\nhttps://svelte.dev/e/unresolved_hydratable`, bold, normal);
	else console.warn(`https://svelte.dev/e/unresolved_hydratable`);
}
// node_modules/svelte/src/internal/server/render-context.js
/** @import { AsyncLocalStorage } from 'node:async_hooks' */
/** @import { RenderContext } from '#server' */
/** @type {Promise<void> | null} */
var current_render = null;
/** @type {RenderContext | null} */
var context = null;
/** @returns {RenderContext} */
function get_render_context() {
	const store = context ?? als?.getStore();
	if (!store) server_context_required();
	return store;
}
/**
* @template T
* @param {() => Promise<T>} fn
* @returns {Promise<T>}
*/
async function with_render_context(fn) {
	context = { hydratable: {
		lookup: /* @__PURE__ */ new Map(),
		comparisons: [],
		unresolved_promises: /* @__PURE__ */ new Map()
	} };
	if (in_webcontainer()) {
		const { promise, resolve } = deferred();
		const previous_render = current_render;
		current_render = promise;
		await previous_render;
		return fn().finally(resolve);
	}
	try {
		if (als === null) async_local_storage_unavailable();
		return als.run(context, fn);
	} finally {
		context = null;
	}
}
/** @type {AsyncLocalStorage<RenderContext | null> | null} */
var als = null;
/** @type {Promise<void> | null} */
var als_import = null;
/**
*
* @returns {Promise<void>}
*/
function init_render_context() {
	als_import ??= import("node:async_hooks").then((hooks) => {
		als = new hooks.AsyncLocalStorage();
	}).then(noop, noop);
	return als_import;
}
function in_webcontainer() {
	return !!globalThis.process?.versions?.webcontainer;
}
// node_modules/svelte/src/internal/server/crypto.js
var text_encoder;
var crypto;
/** @param {string} module_name */
var obfuscated_import = (module_name) => import(
	/* @vite-ignore */
	module_name
);
/** @param {string} data */
async function sha256(data) {
	text_encoder ??= new TextEncoder();
	crypto ??= globalThis.crypto?.subtle?.digest ? globalThis.crypto : (await obfuscated_import("node:crypto")).webcrypto;
	return base64_encode(await crypto.subtle.digest("SHA-256", text_encoder.encode(data)));
}
/**
* @param {Uint8Array} bytes
* @returns {string}
*/
function base64_encode(bytes) {
	if (!browser_fallback_default && globalThis.Buffer) return globalThis.Buffer.from(bytes).toString("base64");
	let binary = "";
	for (let i = 0; i < bytes.length; i++) binary += String.fromCharCode(bytes[i]);
	return btoa(binary);
}
var MAX_ARRAY_INDEX = 2 ** 32 - 1 - 1;
// node_modules/devalue/src/utils.js
/** @type {Record<string, string>} */
var escaped = {
	"<": "\\u003C",
	"\\": "\\\\",
	"\b": "\\b",
	"\f": "\\f",
	"\n": "\\n",
	"\r": "\\r",
	"	": "\\t",
	"\u2028": "\\u2028",
	"\u2029": "\\u2029"
};
var DevalueError = class extends Error {
	/**
	* @param {string} message
	* @param {string[]} keys
	* @param {any} [value] - The value that failed to be serialized
	* @param {any} [root] - The root value being serialized
	*/
	constructor(message, keys, value, root) {
		super(message);
		this.name = "DevalueError";
		this.path = keys.join("");
		this.value = value;
		this.root = root;
	}
};
/** @param {any} thing */
function is_primitive(thing) {
	return thing === null || typeof thing !== "object" && typeof thing !== "function";
}
var object_proto_names = /* @__PURE__ */ Object.getOwnPropertyNames(Object.prototype).sort().join("\0");
/** @param {any} thing */
function is_plain_object(thing) {
	const proto = Object.getPrototypeOf(thing);
	return proto === Object.prototype || proto === null || Object.getPrototypeOf(proto) === null || Object.getOwnPropertyNames(proto).sort().join("\0") === object_proto_names;
}
/** @param {any} thing */
function get_type(thing) {
	return Object.prototype.toString.call(thing).slice(8, -1);
}
/** @param {any} thing */
function is_buffer(thing) {
	return typeof Buffer !== "undefined" && Buffer.isBuffer(thing);
}
/** @param {string} char */
function get_escaped_char(char) {
	switch (char) {
		case "\"": return "\\\"";
		case "<": return "\\u003C";
		case "\\": return "\\\\";
		case "\n": return "\\n";
		case "\r": return "\\r";
		case "	": return "\\t";
		case "\b": return "\\b";
		case "\f": return "\\f";
		case "\u2028": return "\\u2028";
		case "\u2029": return "\\u2029";
		default: return char < " " ? `\\u${char.charCodeAt(0).toString(16).padStart(4, "0")}` : "";
	}
}
/** @param {string} str */
function stringify_string(str) {
	let result = "";
	let last_pos = 0;
	const len = str.length;
	for (let i = 0; i < len; i += 1) {
		const char = str[i];
		const replacement = get_escaped_char(char);
		if (replacement) {
			result += str.slice(last_pos, i) + replacement;
			last_pos = i + 1;
		}
	}
	return `"${last_pos === 0 ? str : result + str.slice(last_pos)}"`;
}
/** @param {Record<string | symbol, any>} object */
function enumerable_symbols(object) {
	return Object.getOwnPropertySymbols(object).filter((symbol) => Object.getOwnPropertyDescriptor(object, symbol).enumerable);
}
var is_identifier = /^[a-zA-Z_$][a-zA-Z_$0-9]*$/;
/** @param {string} key */
function stringify_key(key) {
	return is_identifier.test(key) ? "." + key : "[" + JSON.stringify(key) + "]";
}
/** @param {number} n */
function is_valid_array_index(n) {
	if (!Number.isInteger(n)) return false;
	if (n < 0) return false;
	if (n > MAX_ARRAY_INDEX) return false;
	return true;
}
/** @param {string} s */
function is_valid_array_index_string(s) {
	if (s.length === 0) return false;
	if (s.length > 1 && s.charCodeAt(0) === 48) return false;
	for (let i = 0; i < s.length; i++) {
		const c = s.charCodeAt(i);
		if (c < 48 || c > 57) return false;
	}
	return is_valid_array_index(+s);
}
/**
* Returns the length of the leading run of valid array indices in `keys`.
* @param {readonly string[]} keys
*/
function array_index_cut(keys) {
	for (var i = keys.length - 1; i >= 0; i--) if (is_valid_array_index_string(keys[i])) break;
	return i + 1;
}
/**
* Finds the populated indices of an array.
* @param {unknown[]} array
*/
function valid_array_indices(array) {
	const keys = Object.keys(array);
	keys.length = array_index_cut(keys);
	return keys;
}
// node_modules/devalue/src/uneval.js
var chars = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_$";
var MIN_STRING_LENGTH = 128;
var unsafe_chars = /[<\b\f\n\r\t\0\u2028\u2029]/g;
var reserved = /^(?:do|if|in|for|int|let|new|try|var|byte|case|char|else|enum|goto|long|this|void|with|await|break|catch|class|const|final|float|short|super|throw|while|yield|delete|double|export|import|native|return|switch|throws|typeof|boolean|default|extends|finally|package|private|abstract|continue|debugger|function|volatile|interface|protected|transient|implements|instanceof|synchronized)$/;
/**
* Turn a value into the JavaScript that creates an equivalent value
* @param {any} value
* @param {(value: any, uneval: (value: any) => string) => string | void} [replacer]
*/
function uneval(value, replacer) {
	const counts = /* @__PURE__ */ new Map();
	/** @type {string[]} */
	const keys = [];
	const custom = /* @__PURE__ */ new Map();
	/** @type {Map<string | bigint, string> | undefined} */
	let primitives;
	/** @param {any} thing */
	function stringify_cached_primitive(thing) {
		if (typeof thing === "string" && thing.length >= MIN_STRING_LENGTH || typeof thing === "bigint") {
			primitives ??= /* @__PURE__ */ new Map();
			let literal = primitives.get(thing);
			if (literal === void 0) {
				literal = stringify_primitive(thing);
				primitives.set(thing, literal);
			}
			return literal;
		}
		return stringify_primitive(thing);
	}
	/** @param {any} thing */
	function walk(thing) {
		if (!is_primitive(thing)) {
			if (counts.has(thing)) {
				counts.set(thing, counts.get(thing) + 1);
				return;
			}
			counts.set(thing, 1);
			if (replacer) {
				const str = replacer(thing, (value) => uneval(value, replacer));
				if (typeof str === "string") {
					custom.set(thing, str);
					return;
				}
			}
			if (typeof thing === "function") throw new DevalueError(`Cannot stringify a function`, keys, thing, value);
			switch (get_type(thing)) {
				case "BigInt":
				case "String":
					walk(thing.valueOf());
					return;
				case "Number":
				case "Boolean":
				case "Date":
				case "RegExp":
				case "URL":
				case "URLSearchParams": return;
				case "Array":
					for (const i of valid_array_indices(thing)) {
						keys.push(`[${i}]`);
						walk(thing[i]);
						keys.pop();
					}
					break;
				case "Set":
					Array.from(thing).forEach(walk);
					break;
				case "Map":
					for (const [key, value] of thing) {
						keys.push(`.get(${is_primitive(key) ? stringify_cached_primitive(key) : "..."})`);
						walk(key);
						walk(value);
						keys.pop();
					}
					break;
				case "Int8Array":
				case "Uint8Array":
				case "Uint8ClampedArray":
				case "Int16Array":
				case "Uint16Array":
				case "Float16Array":
				case "Int32Array":
				case "Uint32Array":
				case "Float32Array":
				case "Float64Array":
				case "BigInt64Array":
				case "BigUint64Array":
				case "DataView":
					if (!is_buffer(thing)) walk(thing.buffer);
					return;
				case "ArrayBuffer": return;
				case "Temporal.Duration":
				case "Temporal.Instant":
				case "Temporal.PlainDate":
				case "Temporal.PlainTime":
				case "Temporal.PlainDateTime":
				case "Temporal.PlainMonthDay":
				case "Temporal.PlainYearMonth":
				case "Temporal.ZonedDateTime": return;
				default:
					if (!is_plain_object(thing)) throw new DevalueError(`Cannot stringify arbitrary non-POJOs`, keys, thing, value);
					if (enumerable_symbols(thing).length > 0) throw new DevalueError(`Cannot stringify POJOs with symbolic keys`, keys, thing, value);
					for (const key of Object.keys(thing)) {
						if (key === "__proto__") throw new DevalueError(`Cannot stringify objects with __proto__ keys`, keys, thing, value);
						keys.push(stringify_key(key));
						walk(thing[key]);
						keys.pop();
					}
			}
		} else if (typeof thing === "symbol") throw new DevalueError(`Cannot stringify a Symbol primitive`, keys, thing, value);
		else if (typeof thing === "string" && thing.length >= MIN_STRING_LENGTH || typeof thing === "bigint") counts.set(thing, (counts.get(thing) || 0) + 1);
	}
	walk(value);
	const names = /* @__PURE__ */ new Map();
	/** @type {Array<[any, number]>} */
	const repeated = [];
	counts.forEach((count, thing) => {
		if (count > 1) repeated.push([thing, count]);
	});
	repeated.sort((a, b) => b[1] - a[1]).forEach(([thing, count]) => {
		const name = get_name(names.size);
		if (is_primitive(thing)) {
			const length = stringify_cached_primitive(thing).length;
			if (length * count <= length + (count + 1) * name.length + 25) return;
		}
		names.set(thing, name);
	});
	/**
	* @param {any} thing
	* @returns {string}
	*/
	function stringify(thing) {
		if (names.has(thing)) return names.get(thing);
		if (is_primitive(thing)) return stringify_primitive(thing);
		if (custom.has(thing)) return custom.get(thing);
		const type = get_type(thing);
		switch (type) {
			case "Number":
			case "String":
			case "Boolean":
			case "BigInt": return `Object(${stringify(thing.valueOf())})`;
			case "RegExp":
				const { source, flags } = thing;
				return flags ? `new RegExp(${stringify_string(source)},"${flags}")` : `new RegExp(${stringify_string(source)})`;
			case "Date": return `new Date(${thing.getTime()})`;
			case "URL": return `new URL(${stringify_string(thing.toString())})`;
			case "URLSearchParams": return `new URLSearchParams(${stringify_string(thing.toString())})`;
			case "Array": {
				let has_holes = false;
				let result = "[";
				for (let i = 0; i < thing.length; i += 1) {
					if (i > 0) result += ",";
					if (Object.hasOwn(thing, i)) result += stringify(thing[i]);
					else if (!has_holes) {
						const populated_keys = valid_array_indices(thing);
						const population = populated_keys.length;
						const d = String(thing.length).length;
						const array = stringify_sparse_array(thing.length);
						if (thing.length + 2 > array.length + 18 + population * (d + 2)) return `Object.assign(${array},{${populated_keys.map((k) => `${k}:${stringify(thing[k])}`).join(",")}})`;
						has_holes = true;
					}
				}
				const tail = thing.length === 0 || Object.hasOwn(thing, thing.length - 1) ? "" : ",";
				return result + tail + "]";
			}
			case "Set":
			case "Map": return `new ${type}([${Array.from(thing).map(stringify).join(",")}])`;
			case "Int8Array":
			case "Uint8Array":
			case "Uint8ClampedArray":
			case "Int16Array":
			case "Uint16Array":
			case "Float16Array":
			case "Int32Array":
			case "Uint32Array":
			case "Float32Array":
			case "Float64Array":
			case "BigInt64Array":
			case "BigUint64Array": {
				if (is_buffer(thing)) thing = new Uint8Array(thing);
				let str = `new ${type}`;
				if (!names.has(thing.buffer)) str += `([${stringify_typed_array_elements(type, thing.buffer)}])`;
				else str += `(${stringify(thing.buffer)})`;
				if (thing.byteLength !== thing.buffer.byteLength) {
					const start = thing.byteOffset / thing.BYTES_PER_ELEMENT;
					const end = start + thing.length;
					str += `.subarray(${start},${end})`;
				}
				return str;
			}
			case "DataView": {
				let str = `new DataView`;
				if (!names.has(thing.buffer)) str += `(new Uint8Array([${new Uint8Array(thing.buffer)}]).buffer`;
				else str += `(${stringify(thing.buffer)}`;
				if (thing.byteLength !== thing.buffer.byteLength) str += `,${thing.byteOffset},${thing.byteLength}`;
				return str + ")";
			}
			case "ArrayBuffer": return `new Uint8Array([${new Uint8Array(thing).toString()}]).buffer`;
			case "Temporal.Duration":
			case "Temporal.Instant":
			case "Temporal.PlainDate":
			case "Temporal.PlainTime":
			case "Temporal.PlainDateTime":
			case "Temporal.PlainMonthDay":
			case "Temporal.PlainYearMonth":
			case "Temporal.ZonedDateTime": return `${type}.from(${stringify_string(thing.toString())})`;
			default:
				const keys = Object.keys(thing);
				const obj = keys.map((key) => `${safe_key(key)}:${stringify(thing[key])}`).join(",");
				if (Object.getPrototypeOf(thing) === null) return keys.length > 0 ? `{${obj},__proto__:null}` : `{__proto__:null}`;
				return `{${obj}}`;
		}
	}
	const str = stringify(value);
	if (names.size) {
		/** @type {string[]} */
		const params = [];
		/** @type {string[]} */
		const statements = [];
		/** @type {string[]} */
		const values = [];
		/** @type {string[]} */
		const reconstructions = [];
		names.forEach((name, thing) => {
			params.push(name);
			if (custom.has(thing)) {
				values.push(custom.get(thing));
				return;
			}
			if (is_primitive(thing)) {
				values.push(stringify_cached_primitive(thing));
				return;
			}
			const type = get_type(thing);
			switch (type) {
				case "Number":
				case "String":
				case "Boolean":
				case "BigInt": {
					const primitive = thing.valueOf();
					if (names.has(primitive)) {
						values.push("{}");
						reconstructions.push(`${name}=Object(${stringify(primitive)})`);
					} else values.push(`Object(${stringify(primitive)})`);
					break;
				}
				case "RegExp":
					const { source, flags } = thing;
					const regexp = flags ? `new RegExp(${stringify_string(source)},"${flags}")` : `new RegExp(${stringify_string(source)})`;
					values.push(regexp);
					break;
				case "Date":
					values.push(`new Date(${thing.getTime()})`);
					break;
				case "URL":
					values.push(`new URL(${stringify_string(thing.toString())})`);
					break;
				case "URLSearchParams":
					values.push(`new URLSearchParams(${stringify_string(thing.toString())})`);
					break;
				case "Array": {
					const populated_keys = valid_array_indices(thing);
					values.push(thing.length > 32 + 2 * populated_keys.length ? stringify_sparse_array(thing.length) : `Array(${thing.length})`);
					for (const i of populated_keys) statements.push(`${name}[${i}]=${stringify(thing[i])}`);
					break;
				}
				case "Set": {
					values.push(`new Set`);
					const adds = Array.from(thing).map((v) => `.add(${stringify(v)})`);
					if (adds.length > 0) statements.push(name + adds.join(""));
					break;
				}
				case "Map": {
					values.push(`new Map`);
					const sets = Array.from(thing).map(([k, v]) => `.set(${stringify(k)}, ${stringify(v)})`);
					if (sets.length > 0) statements.push(name + sets.join(""));
					break;
				}
				case "Int8Array":
				case "Uint8Array":
				case "Uint8ClampedArray":
				case "Int16Array":
				case "Uint16Array":
				case "Float16Array":
				case "Int32Array":
				case "Uint32Array":
				case "Float32Array":
				case "Float64Array":
				case "BigInt64Array":
				case "BigUint64Array": {
					if (is_buffer(thing)) thing = new Uint8Array(thing);
					let str = `new ${type}`;
					if (!names.has(thing.buffer)) str += `([${stringify_typed_array_elements(type, thing.buffer)}])`;
					else str += `(${stringify(thing.buffer)})`;
					if (thing.byteLength !== thing.buffer.byteLength) {
						const start = thing.byteOffset / thing.BYTES_PER_ELEMENT;
						const end = start + thing.length;
						str += `.subarray(${start},${end})`;
					}
					values.push(`{}`);
					reconstructions.push(`${name}=${str}`);
					break;
				}
				case "DataView": {
					let str = `new DataView`;
					if (!names.has(thing.buffer)) str += `(new Uint8Array([${new Uint8Array(thing.buffer)}]).buffer`;
					else str += `(${stringify(thing.buffer)}`;
					if (thing.byteLength !== thing.buffer.byteLength) str += `,${thing.byteOffset},${thing.byteLength}`;
					str += ")";
					values.push(`{}`);
					reconstructions.push(`${name}=${str}`);
					break;
				}
				case "ArrayBuffer":
					values.push(`new Uint8Array([${new Uint8Array(thing)}]).buffer`);
					break;
				case "Temporal.Duration":
				case "Temporal.Instant":
				case "Temporal.PlainDate":
				case "Temporal.PlainTime":
				case "Temporal.PlainDateTime":
				case "Temporal.PlainMonthDay":
				case "Temporal.PlainYearMonth":
				case "Temporal.ZonedDateTime":
					values.push(`${type}.from(${stringify_string(thing.toString())})`);
					break;
				default:
					values.push(Object.getPrototypeOf(thing) === null ? "Object.create(null)" : "{}");
					Object.keys(thing).forEach((key) => {
						statements.push(`${name}${safe_prop(key)}=${stringify(thing[key])}`);
					});
			}
		});
		statements.push(`return ${str}`);
		const body = [...reconstructions, ...statements].join(";");
		if (params.length > 65534) return `(function(){var[${params.join(",")}]=arguments[0];${body}}([${values.join(",")}]))`;
		return `(function(${params.join(",")}){${body}}(${values.join(",")}))`;
	} else return str;
}
/**
* Emit an array whose storage is not proportional to its declared length.
* As in the default parse operations, touching and deleting the largest valid
* index forces V8 into dictionary-elements mode before setting the length.
* Merely starting with [] and assigning .length still eagerly allocates.
* @param {number} length
*/
function stringify_sparse_array(length) {
	return `(function(a){a[${MAX_ARRAY_INDEX}]=0;delete a[${MAX_ARRAY_INDEX}];a.length=${length};return a}([]))`;
}
/**
* Serialize the elements of `buffer`, read as `type`, as a comma-separated list.
* The view is created from `type` rather than from the serialized value's own
* constructor, which may be a subclass like Node's `Buffer` whose `toString`
* decodes the bytes instead of listing them.
* `BigInt64Array`/`BigUint64Array` elements are bigints and must be written
* with an `n` suffix, otherwise the emitted `new BigInt64Array([...])` throws.
* @param {string} type
* @param {ArrayBufferLike} buffer
*/
function stringify_typed_array_elements(type, buffer) {
	const array = new globalThis[type](buffer);
	if (type === "BigInt64Array" || type === "BigUint64Array") return Array.from(array, (element) => `${element}n`).join(",");
	if (array instanceof Float32Array || array instanceof Float64Array || typeof Float16Array !== "undefined" && array instanceof Float16Array) return Array.from(array, (element) => Object.is(element, -0) ? "-0" : `${element}`).join(",");
	return array.toString();
}
/** @param {number} num */
function get_name(num) {
	let name = "";
	do {
		name = chars[num % 54] + name;
		num = ~~(num / 54) - 1;
	} while (num >= 0);
	return reserved.test(name) ? `${name}0` : name;
}
/** @param {string} c */
function escape_unsafe_char(c) {
	return escaped[c] || c;
}
/** @param {string} str */
function escape_unsafe_chars(str) {
	return str.replace(unsafe_chars, escape_unsafe_char);
}
/** @param {string} key */
function safe_key(key) {
	return /^[_$a-zA-Z][_$a-zA-Z0-9]*$/.test(key) ? key : escape_unsafe_chars(JSON.stringify(key));
}
/** @param {string} key */
function safe_prop(key) {
	return /^[_$a-zA-Z][_$a-zA-Z0-9]*$/.test(key) ? `.${key}` : `[${escape_unsafe_chars(JSON.stringify(key))}]`;
}
/** @param {any} thing */
function stringify_primitive(thing) {
	const type = typeof thing;
	if (type === "string") return stringify_string(thing);
	if (thing === void 0) return "void 0";
	if (thing === 0 && 1 / thing < 0) return "-0";
	const str = String(thing);
	if (type === "number") return str.replace(/^(-)?0\./, "$1.");
	if (type === "bigint") return thing + "n";
	return str;
}
// node_modules/svelte/src/internal/server/renderer.js
/** @import { Component } from 'svelte' */
/** @import { HydratableContext, SSRContext } from './types.js' */
/** @import { Csp, RenderOutput, SyncRenderOutput, Sha256Source } from '../../server/public.js' */
/** @import { MaybePromise } from '#shared' */
/** @typedef {'head' | 'body'} RendererType */
/** @typedef {{ [key in RendererType]: string }} AccumulatedContent */
/**
* @typedef {string | Renderer} RendererItem
*/
var RenderResult = class {
	/** @type {() => AccumulatedContent} */
	#render;
	/** @type {() => Promise<AccumulatedContent & { hashes: { script: Sha256Source[] } }>} */
	#render_async;
	/** @type {AccumulatedContent | undefined} */
	#sync;
	/** @type {{ script: '' }} */
	#hashes = { script: "" };
	/** @type {Promise<AccumulatedContent & { hashes: { script: Sha256Source[] } }> | undefined} */
	#promise;
	/**
	* @param {() => AccumulatedContent} render
	* @param {() => Promise<AccumulatedContent & { hashes: { script: Sha256Source[] } }>} render_async
	*/
	constructor(render, render_async) {
		this.#render = render;
		this.#render_async = render_async;
	}
	#get() {
		return this.#sync ??= this.#render();
	}
	get html() {
		return this.#get().body;
	}
	get head() {
		return this.#get().head;
	}
	get body() {
		return this.#get().body;
	}
	get hashes() {
		return this.#hashes;
	}
	/**
	* This is not type-safe, but honestly it's the best I can do right now, and it's a straightforward function.
	*
	* @template TResult1
	* @template [TResult2=never]
	* @param {(value: SyncRenderOutput) => TResult1} onfulfilled
	* @param {(reason: unknown) => TResult2} onrejected
	*/
	then(onfulfilled, onrejected) {
		if (!async_mode_flag) {
			const result = this.#get();
			const user_result = onfulfilled({
				head: result.head,
				body: result.body,
				html: result.body,
				hashes: { script: [] }
			});
			return Promise.resolve(user_result);
		}
		this.#promise ??= this.#render_async().then((result) => {
			Object.defineProperty(result, "html", { get: () => {
				html_deprecated();
			} });
			return result;
		});
		return this.#promise.then((result) => onfulfilled(result), onrejected);
	}
};
/**
* Renderers are basically a tree of `string | Renderer`s, where each `Renderer` in the tree represents
* work that may or may not have completed. A renderer can be {@link collect}ed to aggregate the
* content from itself and all of its children, but this will throw if any of the children are
* performing asynchronous work. To asynchronously collect a renderer, just `await` it.
*
* The `string` values within a renderer are always associated with the {@link type} of that renderer. To switch types,
* call {@link child} with a different `type` argument.
*/
var Renderer = class Renderer {
	/**
	* The contents of the renderer.
	* @type {RendererItem[]}
	*/
	#out = [];
	/**
	* Any `onDestroy` callbacks registered during execution of this renderer.
	* @type {(() => void)[] | undefined}
	*/
	#on_destroy = void 0;
	/**
	* Whether this renderer is a component body.
	* @type {boolean}
	*/
	#is_component_body = false;
	/**
	* If set, this renderer is an error boundary. When async collection
	* of the children fails, the failed snippet is rendered instead.
	* @type {{
	* 	failed: (renderer: Renderer, error: unknown, reset: () => void) => void;
	* 	transformError: (error: unknown) => unknown;
	* 	context: SSRContext | null;
	* } | null}
	*/
	#boundary = null;
	/**
	* The type of string content that this renderer is accumulating.
	* @type {RendererType}
	*/
	type;
	/** @type {Renderer | undefined} */
	#parent;
	/**
	* Asynchronous work associated with this renderer
	* @type {Promise<void> | undefined}
	*/
	promise = void 0;
	/**
	* State which is associated with the content tree as a whole.
	* It will be re-exposed, uncopied, on all children.
	* @type {SSRState}
	* @readonly
	*/
	global;
	/**
	* State that is local to the branch it is declared in.
	* It will be shallow-copied to all children.
	*
	* @type {{ select_value: any, multiple: boolean }}
	*/
	local;
	/**
	* @param {SSRState} global
	* @param {Renderer | undefined} [parent]
	*/
	constructor(global, parent) {
		this.#parent = parent;
		this.global = global;
		this.local = parent ? { ...parent.local } : {
			select_value: void 0,
			multiple: false
		};
		this.type = parent ? parent.type : "body";
	}
	/**
	* @param {(renderer: Renderer) => void} fn
	*/
	head(fn) {
		const head = new Renderer(this.global, this);
		head.type = "head";
		this.#out.push(head);
		head.child(fn);
	}
	/**
	* @param {Array<Promise<void>>} blockers
	* @param {(renderer: Renderer) => void} fn
	*/
	async_block(blockers, fn) {
		this.#out.push(BLOCK_OPEN);
		this.async(blockers, fn);
		this.#out.push(BLOCK_CLOSE);
	}
	/**
	* @param {Array<Promise<void>>} blockers
	* @param {(renderer: Renderer) => void} fn
	*/
	async(blockers, fn) {
		let callback = fn;
		if (blockers.length > 0) {
			const context = ssr_context;
			callback = (renderer) => {
				return Promise.all(blockers).then(() => {
					const previous_context = ssr_context;
					try {
						set_ssr_context(context);
						return fn(renderer);
					} finally {
						set_ssr_context(previous_context);
					}
				});
			};
		}
		this.child(callback);
	}
	/**
	* @param {Array<() => void>} thunks
	*/
	run(thunks) {
		const context = ssr_context;
		let promise = Promise.resolve(thunks[0]());
		const promises = [promise];
		if (context !== null && thunks.length > 1) context.i = true;
		for (const fn of thunks.slice(1)) {
			promise = promise.then(() => {
				const previous_context = ssr_context;
				set_ssr_context(context);
				try {
					return fn();
				} finally {
					set_ssr_context(previous_context);
				}
			});
			promises.push(promise);
		}
		promise.catch(noop);
		this.promise = this.global.track(promise);
		return promises;
	}
	/**
	* @param {(renderer: Renderer) => MaybePromise<void>} fn
	*/
	child_block(fn) {
		this.#out.push(BLOCK_OPEN);
		this.child(fn);
		this.#out.push(BLOCK_CLOSE);
	}
	/**
	* Create a child renderer. The child renderer inherits the state from the parent,
	* but has its own content.
	* @param {(renderer: Renderer) => MaybePromise<void>} fn
	*/
	child(fn) {
		const child = new Renderer(this.global, this);
		this.#out.push(child);
		const parent = ssr_context;
		set_ssr_context({
			...ssr_context,
			p: parent,
			c: null,
			r: child,
			i: ssr_context?.i ?? false
		});
		const result = fn(child);
		set_ssr_context(parent);
		if (result instanceof Promise) {
			result.catch(noop);
			result.finally(() => set_ssr_context(null)).catch(noop);
			if (child.global.mode === "sync") await_invalid();
			child.promise = child.global.track(result);
		}
		return child;
	}
	/**
	* Render children inside an error boundary. If the children throw and the API-level
	* `transformError` transform handles the error (doesn't re-throw), the `failed` snippet is
	* rendered instead. Otherwise the error propagates.
	*
	* @param {{ failed?: (renderer: Renderer, error: unknown, reset: () => void) => void }} props
	* @param {(renderer: Renderer) => MaybePromise<void>} children_fn
	*/
	boundary(props, children_fn) {
		const child = new Renderer(this.global, this);
		this.#out.push(child);
		const parent_context = ssr_context;
		if (props.failed) child.#boundary = {
			failed: props.failed,
			transformError: this.global.transformError,
			context: parent_context
		};
		set_ssr_context({
			...ssr_context,
			p: parent_context,
			c: null,
			r: child,
			i: ssr_context?.i ?? false
		});
		try {
			const result = children_fn(child);
			set_ssr_context(parent_context);
			if (result instanceof Promise) {
				if (child.global.mode === "sync") await_invalid();
				result.catch(noop);
				child.promise = child.global.track(result);
			}
		} catch (error) {
			set_ssr_context(parent_context);
			const failed_snippet = props.failed;
			if (!failed_snippet) throw error;
			const result = this.global.transformError(error);
			child.#out.length = 0;
			child.#boundary = null;
			if (result instanceof Promise) {
				if (this.global.mode === "sync") await_invalid();
				child.promise = child.global.track(
					/** @type {Promise<unknown>} */
					result.then((transformed) => {
						set_ssr_context(parent_context);
						child.#out.push(Renderer.#serialize_failed_boundary(transformed));
						failed_snippet(child, transformed, noop);
						child.#out.push(BLOCK_CLOSE);
					})
				);
				child.promise.catch(noop);
			} else {
				child.#out.push(Renderer.#serialize_failed_boundary(result));
				failed_snippet(child, result, noop);
				child.#out.push(BLOCK_CLOSE);
			}
		}
	}
	/**
	* Create a component renderer. The component renderer inherits the state from the parent,
	* but has its own content. It is treated as an ordering boundary for ondestroy callbacks.
	* @param {(renderer: Renderer) => MaybePromise<void>} fn
	* @param {Function} [component_fn]
	* @returns {void}
	*/
	component(fn, component_fn) {
		push(component_fn);
		this.child((renderer) => {
			renderer.#is_component_body = true;
			return fn(renderer);
		});
		pop();
	}
	/**
	* @param {Record<string, any>} attrs
	* @param {(renderer: Renderer) => void} fn
	* @param {string | undefined} [css_hash]
	* @param {Record<string, boolean> | undefined} [classes]
	* @param {Record<string, string> | undefined} [styles]
	* @param {number | undefined} [flags]
	* @param {boolean | undefined} [is_rich]
	* @returns {void}
	*/
	select(attrs, fn, css_hash, classes, styles, flags, is_rich) {
		const { value, defaultValue, ...select_attrs } = attrs;
		if (select_attrs.multiple === "") select_attrs.multiple = true;
		this.push(`<select${attributes(select_attrs, css_hash, classes, styles, flags)}>`);
		this.child((renderer) => {
			renderer.local.select_value = value === void 0 ? defaultValue : value;
			renderer.local.multiple = !!select_attrs.multiple;
			fn(renderer);
		});
		this.push(`${is_rich ? "<!>" : ""}</select>`);
	}
	/**
	* @param {Record<string, any>} attrs
	* @param {string | number | boolean | ((renderer: Renderer) => void)} body
	* @param {string | undefined} [css_hash]
	* @param {Record<string, boolean> | undefined} [classes]
	* @param {Record<string, string> | undefined} [styles]
	* @param {number | undefined} [flags]
	* @param {boolean | undefined} [is_rich]
	*/
	option(attrs, body, css_hash, classes, styles, flags, is_rich) {
		this.#out.push(`<option${attributes(attrs, css_hash, classes, styles, flags)}`);
		/**
		* @param {Renderer} renderer
		* @param {any} value
		* @param {{ head?: string, body: any }} content
		*/
		const close = (renderer, value, { head, body }) => {
			if (has_own_property.call(attrs, "value")) value = attrs.value;
			var select_value = this.local.select_value;
			if (this.local.multiple && is_array(select_value) ? select_value.includes(value) : value === select_value) renderer.#out.push(" selected=\"\"");
			renderer.#out.push(`>${body}${is_rich ? "<!>" : ""}</option>`);
			if (head) renderer.head((child) => child.push(head));
		};
		if (typeof body === "function") this.child((renderer) => {
			const r = new Renderer(this.global, this);
			body(r);
			if (this.global.mode === "async") return r.#collect_content_async().then((content) => {
				close(renderer, content.body.replaceAll("<!---->", ""), content);
			});
			else {
				const content = r.#collect_content();
				close(renderer, content.body.replaceAll("<!---->", ""), content);
			}
		});
		else close(this, body, { body: escape_html(body) });
	}
	/**
	* @param {(renderer: Renderer) => void} fn
	*/
	title(fn) {
		const path = this.get_path();
		/** @param {string} head */
		const close = (head) => {
			this.global.set_title(head, path);
		};
		this.child((renderer) => {
			const r = new Renderer(renderer.global, renderer);
			fn(r);
			if (renderer.global.mode === "async") return r.#collect_content_async().then((content) => {
				close(content.head);
			});
			else {
				const content = r.#collect_content();
				close(content.head);
			}
		});
	}
	/**
	* @param {string | (() => Promise<string>)} content
	*/
	push(content) {
		if (typeof content === "function") this.child(async (renderer) => renderer.push(await content()));
		else this.#out.push(content);
	}
	/**
	* @param {() => void} fn
	*/
	on_destroy(fn) {
		(this.#on_destroy ??= []).push(fn);
	}
	/**
	* @returns {number[]}
	*/
	get_path() {
		return this.#parent ? [...this.#parent.get_path(), this.#parent.#out.indexOf(this)] : [];
	}
	/**
	* @deprecated this is needed for legacy component bindings
	*/
	copy() {
		const copy = new Renderer(this.global, this.#parent);
		copy.type = this.type;
		copy.#out = this.#out.map((item) => item instanceof Renderer ? item.copy() : item);
		copy.promise = this.promise;
		return copy;
	}
	/**
	* @param {Renderer} other
	* @deprecated this is needed for legacy component bindings
	*/
	subsume(other) {
		if (this.global.mode !== other.global.mode) throw new Error("invariant: A renderer cannot switch modes. If you're seeing this, there's a compiler bug. File an issue!");
		this.local = other.local;
		this.#out = other.#out.map((item, i) => {
			const current = this.#out[i];
			if (current instanceof Renderer && item instanceof Renderer) {
				current.subsume(item);
				return current;
			}
			return item;
		});
		this.promise = other.promise;
		this.type = other.type;
	}
	get length() {
		return this.#out.length;
	}
	/**
	* Creates the hydration comment that marks the start of a failed boundary.
	* The error is JSON-serialized and embedded inside an HTML comment for the client
	* to parse during hydration. The JSON is escaped to prevent `-->` or `<!--` sequences
	* from breaking out of the comment (XSS). Uses unicode escapes which `JSON.parse()`
	* handles transparently.
	* @param {unknown} error
	* @returns {string}
	*/
	static #serialize_failed_boundary(error) {
		return `<!--[?${JSON.stringify(error).replace(/>/g, "\\u003e").replace(/</g, "\\u003c")}-->`;
	}
	/**
	* Only available on the server and when compiling with the `server` option.
	* Takes a component and returns an object with `body` and `head` properties on it, which you can use to populate the HTML when server-rendering your app.
	* @template {Record<string, any>} Props
	* @param {Component<Props>} component
	* @param {{ props?: Omit<Props, '$$slots' | '$$events'>; context?: Map<any, any>; idPrefix?: string; csp?: Csp }} [options]
	* @returns {RenderOutput}
	*/
	static render(component, options = {}) {
		return new RenderResult(() => Renderer.#render(component, options), () => init_render_context().then(() => with_render_context(() => Renderer.#render_async(component, options))));
	}
	/**
	* Collect all of the `onDestroy` callbacks registered during rendering. In an async context, this is only safe to call
	* after awaiting `collect_async`.
	*
	* Child renderers are "porous" and don't affect execution order, but component body renderers
	* create ordering boundaries. Within a renderer, callbacks run in order until hitting a component boundary.
	* @returns {Iterable<() => void>}
	*/
	*#collect_on_destroy() {
		for (const component of this.#traverse_components()) yield* component.#collect_ondestroy();
	}
	/**
	* Performs a depth-first search of renderers, yielding the deepest components first, then additional components as we backtrack up the tree.
	* @returns {Iterable<Renderer>}
	*/
	*#traverse_components() {
		for (const child of this.#out) if (typeof child !== "string") yield* child.#traverse_components();
		if (this.#is_component_body) yield this;
	}
	/**
	* @returns {Iterable<() => void>}
	*/
	*#collect_ondestroy() {
		if (this.#on_destroy) for (const fn of this.#on_destroy) yield fn;
		for (const child of this.#out) if (child instanceof Renderer && !child.#is_component_body) yield* child.#collect_ondestroy();
	}
	/**
	* Runs every `onDestroy` callback in this renderer tree. On a failed render,
	* cleanup errors are suppressed so they do not mask the render error.
	* @param {boolean} suppress_errors
	*/
	#run_on_destroy(suppress_errors) {
		let first_error;
		let has_error = false;
		for (const cleanup of this.#collect_on_destroy()) try {
			cleanup();
		} catch (error) {
			if (!suppress_errors && !has_error) {
				first_error = error;
				has_error = true;
			}
		}
		if (has_error) throw first_error;
	}
	/**
	* @param {'sync' | 'async'} mode
	* @param {{ idPrefix?: string; csp?: Csp; transformError?: (error: unknown) => unknown }} options
	* @returns {Renderer}
	*/
	static #create(mode, options) {
		if (options.idPrefix?.includes("--")) invalid_id_prefix();
		return new Renderer(new SSRState(mode, options.idPrefix ? options.idPrefix + "-" : "", options.csp, options.transformError));
	}
	/**
	* Render a component. Throws if any of the children are performing asynchronous work.
	*
	* @template {Record<string, any>} Props
	* @param {Component<Props>} component
	* @param {{ props?: Omit<Props, '$$slots' | '$$events'>; context?: Map<any, any>; idPrefix?: string }} options
	* @returns {AccumulatedContent}
	*/
	static #render(component, options) {
		var previous_context = ssr_context;
		const renderer = Renderer.#create("sync", options);
		/** @type {AccumulatedContent | undefined} */
		let result;
		let render_error;
		let failed = false;
		try {
			try {
				Renderer.#open_render(renderer, component, options);
				result = Renderer.#close_render(renderer.#collect_content(), renderer);
			} catch (error) {
				render_error = error;
				failed = true;
			}
			renderer.#run_on_destroy(failed);
			if (failed) throw render_error;
			return result;
		} finally {
			renderer.global.abort();
			set_ssr_context(previous_context);
		}
	}
	/**
	* Render a component.
	*
	* @template {Record<string, any>} Props
	* @param {Component<Props>} component
	* @param {{ props?: Omit<Props, '$$slots' | '$$events'>; context?: Map<any, any>; idPrefix?: string; csp?: Csp }} options
	* @returns {Promise<AccumulatedContent & { hashes: { script: Sha256Source[] } }>}
	*/
	static async #render_async(component, options) {
		const previous_context = ssr_context;
		const renderer = Renderer.#create("async", options);
		/** @type {(AccumulatedContent & { hashes: { script: Sha256Source[] } }) | undefined} */
		let result;
		let render_error;
		let failed = false;
		try {
			try {
				Renderer.#open_render(renderer, component, options);
				const content = await renderer.#collect_content_async();
				const hydratables = await renderer.#collect_hydratables();
				if (hydratables !== null) content.head = hydratables + content.head;
				result = Renderer.#close_render(content, renderer);
			} catch (error) {
				render_error = error;
				failed = true;
				renderer.global.abort();
				await renderer.global.settle();
			}
			renderer.#run_on_destroy(failed);
			if (failed) throw render_error;
			return result;
		} finally {
			set_ssr_context(previous_context);
			renderer.global.abort();
		}
	}
	/**
	* Collect all of the code from the `out` array and return it as a string, or a promise resolving to a string.
	* @param {AccumulatedContent} content
	* @returns {AccumulatedContent}
	*/
	#collect_content(content = {
		head: "",
		body: ""
	}) {
		for (const item of this.#out) if (typeof item === "string") content[this.type] += item;
		else if (item instanceof Renderer) item.#collect_content(content);
		return content;
	}
	/**
	* Collect all of the code from the `out` array and return it as a string.
	* @param {AccumulatedContent} content
	* @returns {Promise<AccumulatedContent>}
	*/
	async #collect_content_async(content = {
		head: "",
		body: ""
	}) {
		await this.promise;
		for (const item of this.#out) if (typeof item === "string") content[this.type] += item;
		else if (item instanceof Renderer) {
			if (item.#boundary) {
				/** @type {AccumulatedContent} */
				const boundary_content = {
					head: "",
					body: ""
				};
				try {
					await item.#collect_content_async(boundary_content);
					content.head += boundary_content.head;
					content.body += boundary_content.body;
				} catch (error) {
					const { context, failed, transformError } = item.#boundary;
					set_ssr_context(context);
					let promise = transformError(error);
					set_ssr_context(null);
					let transformed = await promise;
					set_ssr_context(context);
					const failed_renderer = new Renderer(item.global, item);
					failed_renderer.type = item.type;
					failed_renderer.#out.push(Renderer.#serialize_failed_boundary(transformed));
					failed(failed_renderer, transformed, noop);
					failed_renderer.#out.push(BLOCK_CLOSE);
					await failed_renderer.#collect_content_async(content);
				}
			} else await item.#collect_content_async(content);
		}
		return content;
	}
	async #collect_hydratables() {
		const ctx = get_render_context().hydratable;
		for (const [_, key] of ctx.unresolved_promises) unresolved_hydratable(key, ctx.lookup.get(key)?.stack ?? "<missing stack trace>");
		for (const comparison of ctx.comparisons) await comparison;
		return await this.#hydratable_block(ctx);
	}
	/**
	* @template {Record<string, any>} Props
	* @param {Renderer} renderer
	* @param {import('svelte').Component<Props>} component
	* @param {{ props?: Omit<Props, '$$slots' | '$$events'>; context?: Map<any, any>; idPrefix?: string; csp?: Csp; transformError?: (error: unknown) => unknown }} options
	* @returns {void}
	*/
	static #open_render(renderer, component, options) {
		var previous_context = ssr_context;
		try {
			set_ssr_context({
				p: null,
				c: options.context ?? null,
				r: renderer,
				i: false
			});
			renderer.push(BLOCK_OPEN);
			component(renderer, options.props ?? {});
			renderer.push(BLOCK_CLOSE);
		} finally {
			set_ssr_context(previous_context);
		}
	}
	/**
	* @param {AccumulatedContent} content
	* @param {Renderer} renderer
	* @returns {AccumulatedContent & { hashes: { script: Sha256Source[] } }}
	*/
	static #close_render(content, renderer) {
		let head = content.head + renderer.global.get_title();
		let body = content.body;
		for (const { hash, code } of renderer.global.css) head += `<style id="${hash}">${code}</style>`;
		return {
			head,
			body,
			hashes: { script: renderer.global.csp.script_hashes }
		};
	}
	/**
	* @param {HydratableContext} ctx
	*/
	async #hydratable_block(ctx) {
		if (ctx.lookup.size === 0) return null;
		let entries = [];
		let has_promises = false;
		for (const [k, v] of ctx.lookup) {
			if (v.promises) {
				has_promises = true;
				for (const p of v.promises) await p;
			}
			entries.push(`[${uneval(k)},${v.serialized}]`);
		}
		let prelude = `const h = (window.__svelte ??= {}).h ??= new Map();`;
		if (has_promises) prelude = `const r = (v) => Promise.resolve(v);
				${prelude}`;
		const body = `
			{
				${prelude}

				for (const [k, v] of [
					${entries.join(",\n					")}
				]) {
					h.set(k, v);
				}
			}
		`;
		let csp_attr = "";
		if (this.global.csp.nonce) csp_attr = ` nonce="${this.global.csp.nonce}"`;
		else if (this.global.csp.hash) {
			const hash = await sha256(body);
			this.global.csp.script_hashes.push(`sha256-${hash}`);
		}
		return `\n\t\t<script${csp_attr}>${body}<\/script>`;
	}
};
var SSRState = class {
	/** @readonly @type {Csp & { script_hashes: Sha256Source[] }} */
	csp;
	/** @readonly @type {'sync' | 'async'} */
	mode;
	/** @readonly @type {() => string} */
	uid;
	/** @readonly @type {Set<{ hash: string; code: string }>} */
	css = /* @__PURE__ */ new Set();
	/** @type {Set<Promise<unknown>>} */
	#pending = /* @__PURE__ */ new Set();
	/** @type {AbortController | null} */
	#controller = null;
	#aborted = false;
	/**
	* `transformError` passed to `render`. Called when an error boundary catches an error.
	* Throws by default if unset in `render`.
	* @type {(error: unknown) => unknown}
	*/
	transformError;
	/** @type {{ path: number[], value: string }} */
	#title = {
		path: [],
		value: ""
	};
	/**
	* @param {'sync' | 'async'} mode
	* @param {string} id_prefix
	* @param {Csp} csp
	* @param {((error: unknown) => unknown) | undefined} [transformError]
	*/
	constructor(mode, id_prefix = "", csp = { hash: false }, transformError) {
		this.mode = mode;
		this.csp = {
			...csp,
			script_hashes: []
		};
		this.transformError = transformError ?? ((error) => {
			throw error;
		});
		let uid = 1;
		this.uid = () => `${id_prefix}s${uid++}`;
	}
	/**
	* @template T
	* @param {Promise<T>} promise
	* @returns {Promise<T>}
	*/
	track(promise) {
		this.#pending.add(promise);
		promise.then(() => this.#pending.delete(promise), () => this.#pending.delete(promise));
		return promise;
	}
	async settle() {
		while (this.#pending.size > 0) await Promise.allSettled([...this.#pending]);
	}
	abort() {
		if (this.#aborted) return;
		this.#aborted = true;
		this.#controller?.abort(STALE_REACTION);
	}
	get_abort_signal() {
		const controller = this.#controller ??= new AbortController();
		if (this.#aborted) controller.abort(STALE_REACTION);
		return controller.signal;
	}
	get_title() {
		return this.#title.value;
	}
	/**
	* Performs a depth-first (lexicographic) comparison using the path. Rejects sets
	* from earlier than or equal to the current value.
	* @param {string} value
	* @param {number[]} path
	*/
	set_title(value, path) {
		const current = this.#title.path;
		let i = 0;
		let l = Math.min(path.length, current.length);
		while (i < l && path[i] === current[i]) i += 1;
		if (path[i] === void 0) return;
		if (current[i] === void 0 || path[i] > current[i]) {
			this.#title.path = path;
			this.#title.value = value;
		}
	}
};
// node_modules/svelte/src/internal/server/index.js
var INVALID_ATTR_NAME_CHAR_REGEX = /[\s'">/=\u{FDD0}-\u{FDEF}\u{FFFE}\u{FFFF}\u{1FFFE}\u{1FFFF}\u{2FFFE}\u{2FFFF}\u{3FFFE}\u{3FFFF}\u{4FFFE}\u{4FFFF}\u{5FFFE}\u{5FFFF}\u{6FFFE}\u{6FFFF}\u{7FFFE}\u{7FFFF}\u{8FFFE}\u{8FFFF}\u{9FFFE}\u{9FFFF}\u{AFFFE}\u{AFFFF}\u{BFFFE}\u{BFFFF}\u{CFFFE}\u{CFFFF}\u{DFFFE}\u{DFFFF}\u{EFFFE}\u{EFFFF}\u{FFFFE}\u{FFFFF}\u{10FFFE}\u{10FFFF}]/u;
/**
* Only available on the server and when compiling with the `server` option.
* Takes a component and returns an object with `body` and `head` properties on it, which you can use to populate the HTML when server-rendering your app.
* @template {Record<string, any>} Props
* @param {Component<Props> | ComponentType<SvelteComponent<Props>>} component
* @param {{ props?: Omit<Props, '$$slots' | '$$events'>; context?: Map<any, any>; idPrefix?: string; csp?: Csp; transformError?: (error: unknown) => unknown }} [options]
* @returns {RenderOutput}
*/
function render$1(component, options = {}) {
	if (options.csp?.hash && options.csp.nonce) invalid_csp();
	return Renderer.render(component, options);
}
/**
* @param {string} hash
* @param {Renderer} renderer
* @param {(renderer: Renderer) => Promise<void> | void} fn
* @returns {void}
*/
function head(hash, renderer, fn) {
	renderer.head((renderer) => {
		renderer.push(`<!--${hash}-->`);
		renderer.child(fn);
		renderer.push(EMPTY_COMMENT);
	});
}
/**
* @param {Record<string, unknown>} attrs
* @param {string} [css_hash]
* @param {Record<string, boolean>} [classes]
* @param {Record<string, string>} [styles]
* @param {number} [flags]
* @returns {string}
*/
function attributes(attrs, css_hash, classes, styles, flags = 0) {
	if (styles) attrs.style = to_style(attrs.style, styles);
	if (attrs.class) attrs.class = clsx(attrs.class);
	if (css_hash || classes) attrs.class = to_class(attrs.class, css_hash, classes);
	let attr_str = "";
	let name;
	const is_html = (flags & 1) === 0;
	const lowercase = (flags & 2) === 0;
	const is_input = (flags & 4) !== 0;
	const names = Object.keys(attrs);
	outer: for (let i = 0; i < names.length; i++) {
		name = names[i];
		if (typeof attrs[name] === "function") continue;
		if (name[0] === "$" && name[1] === "$") continue;
		if (name === "" || INVALID_ATTR_NAME_CHAR_REGEX.test(name)) continue;
		var value = attrs[name];
		var lower = name.toLowerCase();
		if (lowercase) name = lower;
		if (lower.length > 2 && lower.startsWith("on")) continue;
		if (is_input) {
			if (name === "defaultvalue" || name === "defaultchecked") {
				name = name === "defaultvalue" ? "value" : "checked";
				if (name in attrs) continue;
				for (let j = 0; j < names.length; j++) if (names[j].toLowerCase() === name) continue outer;
			}
		}
		attr_str += attr(name, value, is_html && is_boolean_attribute(name));
	}
	return attr_str;
}
/**
* @param {any} value
* @param {string | undefined} [hash]
* @param {Record<string, boolean>} [directives]
*/
function attr_class(value, hash, directives) {
	var result = to_class(value, hash, directives);
	return result ? ` class="${escape_html(result, true)}"` : "";
}
/** @param {any} array_like_or_iterator */
function ensure_array_like(array_like_or_iterator) {
	if (array_like_or_iterator) return array_like_or_iterator.length !== void 0 ? array_like_or_iterator : Array.from(array_like_or_iterator);
	return [];
}
/**
* @template V
* @param {() => V} get_value
*/
function once(get_value) {
	let value = UNINITIALIZED;
	return () => {
		if (value === UNINITIALIZED) value = get_value();
		return value;
	};
}
/**
* Create an unique ID
* @param {Renderer} renderer
* @returns {string}
*/
function props_id(renderer) {
	const uid = renderer.global.uid();
	renderer.push("<!--$" + uid + "-->");
	return uid;
}
/**
* @template T
* @param {()=>T} fn
* @returns {(new_value?: T) => (T | void)}
*/
function derived(fn) {
	const get_value = ssr_context === null ? fn : once(fn);
	/** @type {T | undefined} */
	let updated_value;
	return function(new_value) {
		if (arguments.length === 0) return updated_value ?? get_value();
		updated_value = new_value;
		return updated_value;
	};
}
// node_modules/@connectrpc/connect/dist/esm/code.js
/**
* Connect represents categories of errors as codes, and each code maps to a
* specific HTTP status code. The codes and their semantics were chosen to
* match gRPC. Only the codes below are valid — there are no user-defined
* codes.
*
* See the specification at https://connectrpc.com/docs/protocol#error-codes
* for details.
*/
var Code;
(function(Code) {
	/**
	* Canceled, usually by the user
	*/
	Code[Code["Canceled"] = 1] = "Canceled";
	/**
	* Unknown error
	*/
	Code[Code["Unknown"] = 2] = "Unknown";
	/**
	* Argument invalid regardless of system state
	*/
	Code[Code["InvalidArgument"] = 3] = "InvalidArgument";
	/**
	* Operation expired, may or may not have completed.
	*/
	Code[Code["DeadlineExceeded"] = 4] = "DeadlineExceeded";
	/**
	* Entity not found.
	*/
	Code[Code["NotFound"] = 5] = "NotFound";
	/**
	* Entity already exists.
	*/
	Code[Code["AlreadyExists"] = 6] = "AlreadyExists";
	/**
	* Operation not authorized.
	*/
	Code[Code["PermissionDenied"] = 7] = "PermissionDenied";
	/**
	* Quota exhausted.
	*/
	Code[Code["ResourceExhausted"] = 8] = "ResourceExhausted";
	/**
	* Argument invalid in current system state.
	*/
	Code[Code["FailedPrecondition"] = 9] = "FailedPrecondition";
	/**
	* Operation aborted.
	*/
	Code[Code["Aborted"] = 10] = "Aborted";
	/**
	* Out of bounds, use instead of FailedPrecondition.
	*/
	Code[Code["OutOfRange"] = 11] = "OutOfRange";
	/**
	* Operation not implemented or disabled.
	*/
	Code[Code["Unimplemented"] = 12] = "Unimplemented";
	/**
	* Internal error, reserved for "serious errors".
	*/
	Code[Code["Internal"] = 13] = "Internal";
	/**
	* Unavailable, client should back off and retry.
	*/
	Code[Code["Unavailable"] = 14] = "Unavailable";
	/**
	* Unrecoverable data loss or corruption.
	*/
	Code[Code["DataLoss"] = 15] = "DataLoss";
	/**
	* Request isn't authenticated.
	*/
	Code[Code["Unauthenticated"] = 16] = "Unauthenticated";
})(Code || (Code = {}));
// node_modules/@bufbuild/protobuf/dist/esm/is-message.js
/**
* Determine whether the given `arg` is a message.
* If `desc` is set, determine whether `arg` is this specific message.
*/
function isMessage(arg, schema) {
	if (!(arg !== null && typeof arg == "object" && "$typeName" in arg && typeof arg.$typeName == "string")) return false;
	if (schema === void 0) return true;
	return schema.typeName === arg.$typeName;
}
// node_modules/@bufbuild/protobuf/dist/esm/descriptors.js
/**
* Scalar value types. This is a subset of field types declared by protobuf
* enum google.protobuf.FieldDescriptorProto.Type The types GROUP and MESSAGE
* are omitted, but the numerical values are identical.
*/
var ScalarType;
(function(ScalarType) {
	ScalarType[ScalarType["DOUBLE"] = 1] = "DOUBLE";
	ScalarType[ScalarType["FLOAT"] = 2] = "FLOAT";
	ScalarType[ScalarType["INT64"] = 3] = "INT64";
	ScalarType[ScalarType["UINT64"] = 4] = "UINT64";
	ScalarType[ScalarType["INT32"] = 5] = "INT32";
	ScalarType[ScalarType["FIXED64"] = 6] = "FIXED64";
	ScalarType[ScalarType["FIXED32"] = 7] = "FIXED32";
	ScalarType[ScalarType["BOOL"] = 8] = "BOOL";
	ScalarType[ScalarType["STRING"] = 9] = "STRING";
	ScalarType[ScalarType["BYTES"] = 12] = "BYTES";
	ScalarType[ScalarType["UINT32"] = 13] = "UINT32";
	ScalarType[ScalarType["SFIXED32"] = 15] = "SFIXED32";
	ScalarType[ScalarType["SFIXED64"] = 16] = "SFIXED64";
	ScalarType[ScalarType["SINT32"] = 17] = "SINT32";
	ScalarType[ScalarType["SINT64"] = 18] = "SINT64";
})(ScalarType || (ScalarType = {}));
// node_modules/@bufbuild/protobuf/dist/esm/wire/varint.js
/**
* Read a 64 bit varint as two JS numbers.
*
* Stores the low and high words on the reader.
*
* Copyright 2008 Google Inc.  All rights reserved.
*
* See https://github.com/protocolbuffers/protobuf/blob/8a71927d74a4ce34efe2d8769fda198f52d20d12/js/experimental/runtime/kernel/buffer_decoder.js#L175
*/
function varint64read() {
	const buf = this.buf;
	let pos = this.pos;
	let lo = 0;
	let hi = 0;
	for (let shift = 0; shift < 28; shift += 7) {
		const b = buf[pos++];
		lo |= (b & 127) << shift;
		if ((b & 128) == 0) {
			this.pos = pos;
			this.assertBounds();
			this.varint64Lo = lo;
			this.varint64Hi = hi;
			return;
		}
	}
	const middleByte = buf[pos++];
	lo |= (middleByte & 15) << 28;
	hi = (middleByte & 112) >> 4;
	if ((middleByte & 128) == 0) {
		this.pos = pos;
		this.assertBounds();
		this.varint64Lo = lo;
		this.varint64Hi = hi;
		return;
	}
	for (let shift = 3; shift <= 31; shift += 7) {
		const b = buf[pos++];
		hi |= (b & 127) << shift;
		if ((b & 128) == 0) {
			this.pos = pos;
			this.assertBounds();
			this.varint64Lo = lo;
			this.varint64Hi = hi;
			return;
		}
	}
	throw new Error("invalid varint");
}
var TWO_PWR_32_DBL = 4294967296;
/**
* Parse decimal string of 64 bit integer value as two JS numbers.
*
* Copyright 2008 Google Inc.  All rights reserved.
*
* See https://github.com/protocolbuffers/protobuf-javascript/blob/a428c58273abad07c66071d9753bc4d1289de426/experimental/runtime/int64.js#L10
*/
function int64FromString(dec) {
	const minus = dec[0] === "-";
	if (minus) dec = dec.slice(1);
	const base = 1e6;
	let lowBits = 0;
	let highBits = 0;
	function add1e6digit(begin, end) {
		const digit1e6 = Number(dec.slice(begin, end));
		highBits *= base;
		lowBits = lowBits * base + digit1e6;
		if (lowBits >= TWO_PWR_32_DBL) {
			highBits = highBits + (lowBits / TWO_PWR_32_DBL | 0);
			lowBits = lowBits % TWO_PWR_32_DBL;
		}
	}
	add1e6digit(-24, -18);
	add1e6digit(-18, -12);
	add1e6digit(-12, -6);
	add1e6digit(-6);
	return minus ? negate(lowBits, highBits) : newBits(lowBits, highBits);
}
/**
* Losslessly converts a 64-bit signed integer in 32:32 split representation
* into a decimal string.
*
* Copyright 2008 Google Inc.  All rights reserved.
*
* See https://github.com/protocolbuffers/protobuf-javascript/blob/a428c58273abad07c66071d9753bc4d1289de426/experimental/runtime/int64.js#L10
*/
function int64ToString(lo, hi) {
	let bits = newBits(lo, hi);
	const negative = bits.hi & 2147483648;
	if (negative) bits = negate(bits.lo, bits.hi);
	const result = uInt64ToString(bits.lo, bits.hi);
	return negative ? "-" + result : result;
}
/**
* Losslessly converts a 64-bit unsigned integer in 32:32 split representation
* into a decimal string.
*
* Copyright 2008 Google Inc.  All rights reserved.
*
* See https://github.com/protocolbuffers/protobuf-javascript/blob/a428c58273abad07c66071d9753bc4d1289de426/experimental/runtime/int64.js#L10
*/
function uInt64ToString(lo, hi) {
	({lo, hi} = toUnsigned(lo, hi));
	if (hi <= 2097151) return String(TWO_PWR_32_DBL * hi + lo);
	const low = lo & 16777215;
	const mid = (lo >>> 24 | hi << 8) & 16777215;
	const high = hi >> 16 & 65535;
	let digitA = low + mid * 6777216 + high * 6710656;
	let digitB = mid + high * 8147497;
	let digitC = high * 2;
	const base = 1e7;
	if (digitA >= base) {
		digitB += Math.floor(digitA / base);
		digitA %= base;
	}
	if (digitB >= base) {
		digitC += Math.floor(digitB / base);
		digitB %= base;
	}
	return digitC.toString() + decimalFrom1e7WithLeadingZeros(digitB) + decimalFrom1e7WithLeadingZeros(digitA);
}
function toUnsigned(lo, hi) {
	return {
		lo: lo >>> 0,
		hi: hi >>> 0
	};
}
function newBits(lo, hi) {
	return {
		lo: lo | 0,
		hi: hi | 0
	};
}
/**
* Returns two's compliment negation of input.
* @see https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Operators/Bitwise_Operators#Signed_32-bit_integers
*/
function negate(lowBits, highBits) {
	highBits = ~highBits;
	if (lowBits) lowBits = ~lowBits + 1;
	else highBits += 1;
	return newBits(lowBits, highBits);
}
/**
* Returns decimal representation of digit1e7 with leading zeros.
*/
var decimalFrom1e7WithLeadingZeros = (digit1e7) => {
	const partial = String(digit1e7);
	return "0000000".slice(partial.length) + partial;
};
/**
* Write a 32 bit varint, signed or unsigned. Same as `varint64write(0, value, bytes)`
*
* Copyright 2008 Google Inc.  All rights reserved.
*
* See https://github.com/protocolbuffers/protobuf/blob/1b18833f4f2a2f681f4e4a25cdf3b0a43115ec26/js/binary/encoder.js#L144
*/
function varint32write(value, bytes) {
	if (value >>> 0 < 128) {
		bytes.push(value);
		return;
	}
	if (value >= 0) {
		while (value > 127) {
			bytes.push(value & 127 | 128);
			value = value >>> 7;
		}
		bytes.push(value);
	} else {
		for (let i = 0; i < 9; i++) {
			bytes.push(value & 127 | 128);
			value = value >> 7;
		}
		bytes.push(1);
	}
}
/**
* Read an unsigned 32 bit varint.
*
* See https://github.com/protocolbuffers/protobuf/blob/8a71927d74a4ce34efe2d8769fda198f52d20d12/js/experimental/runtime/kernel/buffer_decoder.js#L220
*/
function varint32read() {
	let b = this.buf[this.pos++];
	if ((b & 128) === 0) {
		this.assertBounds();
		return b;
	}
	let result = b & 127;
	b = this.buf[this.pos++];
	result |= (b & 127) << 7;
	if ((b & 128) === 0) {
		this.assertBounds();
		return result;
	}
	b = this.buf[this.pos++];
	result |= (b & 127) << 14;
	if ((b & 128) === 0) {
		this.assertBounds();
		return result;
	}
	b = this.buf[this.pos++];
	result |= (b & 127) << 21;
	if ((b & 128) === 0) {
		this.assertBounds();
		return result;
	}
	b = this.buf[this.pos++];
	result |= (b & 15) << 28;
	for (let readBytes = 5; (b & 128) !== 0 && readBytes < 10; readBytes++) b = this.buf[this.pos++];
	if ((b & 128) !== 0) throw new Error("invalid varint");
	this.assertBounds();
	return result >>> 0;
}
// node_modules/@bufbuild/protobuf/dist/esm/proto-int64.js
/**
* Int64Support for the current environment.
*/
var protoInt64 = /*@__PURE__*/ makeInt64Support();
function makeInt64Support() {
	const dv = /* @__PURE__ */ new DataView(/* @__PURE__ */ new ArrayBuffer(8));
	if (typeof BigInt === "function" && typeof dv.getBigInt64 === "function" && typeof dv.getBigUint64 === "function" && typeof dv.setBigInt64 === "function" && typeof dv.setBigUint64 === "function" && (!!globalThis.Deno || !!globalThis.Bun || typeof process != "object" || typeof process.env != "object" || process.env.BUF_BIGINT_DISABLE !== "1")) {
		const MIN = BigInt("-9223372036854775808");
		const MAX = BigInt("9223372036854775807");
		const UMIN = BigInt("0");
		const UMAX = BigInt("18446744073709551615");
		return {
			zero: BigInt(0),
			supported: true,
			parse(value) {
				const bi = typeof value == "bigint" ? value : BigInt(value);
				if (bi > MAX || bi < MIN) throw new Error(`invalid int64: ${value}`);
				return bi;
			},
			uParse(value) {
				const bi = typeof value == "bigint" ? value : BigInt(value);
				if (bi > UMAX || bi < UMIN) throw new Error(`invalid uint64: ${value}`);
				return bi;
			},
			enc(value) {
				dv.setBigInt64(0, this.parse(value), true);
				return {
					lo: dv.getInt32(0, true),
					hi: dv.getInt32(4, true)
				};
			},
			uEnc(value) {
				dv.setBigInt64(0, this.uParse(value), true);
				return {
					lo: dv.getInt32(0, true),
					hi: dv.getInt32(4, true)
				};
			},
			dec(lo, hi) {
				dv.setInt32(0, lo, true);
				dv.setInt32(4, hi, true);
				return dv.getBigInt64(0, true);
			},
			uDec(lo, hi) {
				dv.setInt32(0, lo, true);
				dv.setInt32(4, hi, true);
				return dv.getBigUint64(0, true);
			}
		};
	}
	return {
		zero: "0",
		supported: false,
		parse(value) {
			if (typeof value != "string") value = value.toString();
			assertInt64String(value);
			return value;
		},
		uParse(value) {
			if (typeof value != "string") value = value.toString();
			assertUInt64String(value);
			return value;
		},
		enc(value) {
			if (typeof value != "string") value = value.toString();
			assertInt64String(value);
			return int64FromString(value);
		},
		uEnc(value) {
			if (typeof value != "string") value = value.toString();
			assertUInt64String(value);
			return int64FromString(value);
		},
		dec(lo, hi) {
			return int64ToString(lo, hi);
		},
		uDec(lo, hi) {
			return uInt64ToString(lo, hi);
		}
	};
}
function assertInt64String(value) {
	if (!/^-?[0-9]+$/.test(value)) throw new Error("invalid int64: " + value);
}
function assertUInt64String(value) {
	if (!/^[0-9]+$/.test(value)) throw new Error("invalid uint64: " + value);
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/scalar.js
/**
* Returns the zero value for the given scalar type, the value a field of this
* type has when unset: 0 for numeric types, "" for strings, false for
* booleans, and an empty Uint8Array for bytes. For 64-bit integer types, the
* result is "0" when longAsString is true, otherwise 0n.
*
* This is the type's zero value, not a proto2 custom field default. For float
* and double it is +0; isScalarZeroValue treats only +0, not -0, as this value.
*/
function scalarZeroValue(type, longAsString) {
	switch (type) {
		case ScalarType.STRING: return "";
		case ScalarType.BOOL: return false;
		case ScalarType.DOUBLE:
		case ScalarType.FLOAT: return 0;
		case ScalarType.INT64:
		case ScalarType.UINT64:
		case ScalarType.SFIXED64:
		case ScalarType.FIXED64:
		case ScalarType.SINT64: return longAsString ? "0" : protoInt64.zero;
		case ScalarType.BYTES: return /* @__PURE__ */ new Uint8Array(0);
		default: return 0;
	}
}
/**
* Returns true if the value is the zero value for the given scalar type: `0`
* for numeric types, `false` for booleans, `""` for strings, and an empty
* Uint8Array for bytes.
*
* This is the implicit-presence default check. A singular field with implicit
* presence is treated as unset, and omitted from the wire, when its value is
* the zero value. With explicit presence, or in repeated and map fields,
* presence is structural and this function does not apply.
*
* Note that -0 is NOT a zero value for float and double: under implicit
* presence, +0 is omitted from the wire but -0 is written, following the
* proto3 specification. As a result this can disagree with scalarEquals, which
* compares by value and treats -0 as equal to 0.
*/
function isScalarZeroValue(type, value) {
	switch (type) {
		case ScalarType.BOOL: return value === false;
		case ScalarType.STRING: return value === "";
		case ScalarType.BYTES: return value instanceof Uint8Array && !value.byteLength;
		case ScalarType.DOUBLE:
		case ScalarType.FLOAT: return Object.is(value, 0);
		default: return value == 0;
	}
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/unsafe.js
var IMPLICIT$5 = 2;
var unsafeLocal = Symbol.for("reflect unsafe local");
/**
* Return the selected field of a oneof group.
*
* @private
*/
function unsafeOneofCase(target, oneof) {
	const c = target[oneof.localName].case;
	if (c === void 0) return c;
	return oneof.fields.find((f) => f.localName === c);
}
/**
* Returns true if the field is set.
*
* @private
*/
function unsafeIsSet(target, field) {
	const name = field.localName;
	if (field.oneof) return target[field.oneof.localName].case === name;
	if (field.presence != IMPLICIT$5) return target[name] !== void 0 && Object.prototype.hasOwnProperty.call(target, name);
	switch (field.fieldKind) {
		case "list": return target[name].length > 0;
		case "map": return Object.keys(target[name]).length > 0;
		case "scalar": return !isScalarZeroValue(field.scalar, target[name]);
		case "enum": return target[name] !== field.enum.values[0].number;
	}
	throw new Error("message field with implicit presence");
}
/**
* Returns true if the field is set, but only for singular fields with explicit
* presence (proto2).
*
* @private
*/
function unsafeIsSetExplicit(target, localName) {
	return Object.prototype.hasOwnProperty.call(target, localName) && target[localName] !== void 0;
}
/**
* Return a field value, respecting oneof groups.
*
* @private
*/
function unsafeGet(target, field) {
	if (field.oneof) {
		const oneof = target[field.oneof.localName];
		if (oneof.case === field.localName) return oneof.value;
		return;
	}
	return target[field.localName];
}
/**
* Set a field value, respecting oneof groups.
*
* @private
*/
function unsafeSet(target, field, value) {
	if (field.oneof) target[field.oneof.localName] = {
		case: field.localName,
		value
	};
	else target[field.localName] = value;
}
/**
* Set a property, treating __proto__ as an own data property.
*
* @private
*/
function setOwn(obj, key, value) {
	if (key === "__proto__") Object.defineProperty(obj, "__proto__", {
		value,
		writable: true,
		enumerable: true,
		configurable: true
	});
	else obj[key] = value;
}
/**
* Get a property, disregarding inherited members.
*
* @private
*/
function getOwn(obj, key) {
	return Object.prototype.hasOwnProperty.call(obj, key) ? obj[key] : void 0;
}
/**
* Resets the field, so that unsafeIsSet() will return false.
*
* @private
*/
function unsafeClear(target, field) {
	const name = field.localName;
	if (field.oneof) {
		const oneofLocalName = field.oneof.localName;
		if (target[oneofLocalName].case === name) target[oneofLocalName] = { case: void 0 };
	} else if (field.presence != IMPLICIT$5) delete target[name];
	else switch (field.fieldKind) {
		case "map":
			target[name] = {};
			break;
		case "list":
			target[name] = [];
			break;
		case "enum":
			target[name] = field.enum.values[0].number;
			break;
		case "scalar": target[name] = scalarZeroValue(field.scalar, field.longAsString);
	}
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/guard.js
function isObject(arg) {
	return arg !== null && typeof arg == "object" && !Array.isArray(arg);
}
function isReflectList(arg, field) {
	var _a, _b, _c, _d;
	if (isObject(arg) && unsafeLocal in arg && "add" in arg && "field" in arg && typeof arg.field == "function") {
		if (field !== void 0) {
			const a = field;
			const b = arg.field();
			return a.listKind == b.listKind && a.scalar === b.scalar && ((_a = a.message) === null || _a === void 0 ? void 0 : _a.typeName) === ((_b = b.message) === null || _b === void 0 ? void 0 : _b.typeName) && ((_c = a.enum) === null || _c === void 0 ? void 0 : _c.typeName) === ((_d = b.enum) === null || _d === void 0 ? void 0 : _d.typeName);
		}
		return true;
	}
	return false;
}
function isReflectMap(arg, field) {
	var _a, _b, _c, _d;
	if (isObject(arg) && unsafeLocal in arg && "has" in arg && "field" in arg && typeof arg.field == "function") {
		if (field !== void 0) {
			const a = field, b = arg.field();
			return a.mapKey === b.mapKey && a.mapKind == b.mapKind && a.scalar === b.scalar && ((_a = a.message) === null || _a === void 0 ? void 0 : _a.typeName) === ((_b = b.message) === null || _b === void 0 ? void 0 : _b.typeName) && ((_c = a.enum) === null || _c === void 0 ? void 0 : _c.typeName) === ((_d = b.enum) === null || _d === void 0 ? void 0 : _d.typeName);
		}
		return true;
	}
	return false;
}
function isReflectMessage(arg, messageDesc) {
	return isObject(arg) && unsafeLocal in arg && "desc" in arg && isObject(arg.desc) && arg.desc.kind === "message" && (messageDesc === void 0 || arg.desc.typeName == messageDesc.typeName);
}
// node_modules/@bufbuild/protobuf/dist/esm/wkt/wrappers.js
function isWrapper(arg) {
	return isWrapperTypeName(arg.$typeName);
}
function isWrapperDesc(messageDesc) {
	const f = messageDesc.fields[0];
	return isWrapperTypeName(messageDesc.typeName) && f !== void 0 && f.fieldKind == "scalar" && f.name == "value" && f.number == 1;
}
/**
* Returns true if the descriptor is a well-known type with a custom JSON
* representation per the protobuf JSON spec. Examples: Timestamp as an
* RFC 3339 string, Duration as "5s", wrappers as the unwrapped scalar.
*
* When packed inside `google.protobuf.Any`, these messages are serialized
* as `{"@type": ..., "value": <custom form>}`; all other messages embed
* their fields directly.
*/
function hasCustomJsonRepresentation(desc) {
	switch (desc.typeName) {
		case "google.protobuf.Any":
		case "google.protobuf.Timestamp":
		case "google.protobuf.Duration":
		case "google.protobuf.FieldMask":
		case "google.protobuf.Struct":
		case "google.protobuf.Value":
		case "google.protobuf.ListValue": return true;
		default: return isWrapperDesc(desc);
	}
}
var wrapperTypeNames = /*@__PURE__*/ new Set([
	"google.protobuf.DoubleValue",
	"google.protobuf.FloatValue",
	"google.protobuf.Int64Value",
	"google.protobuf.UInt64Value",
	"google.protobuf.Int32Value",
	"google.protobuf.UInt32Value",
	"google.protobuf.BoolValue",
	"google.protobuf.StringValue",
	"google.protobuf.BytesValue"
]);
function isWrapperTypeName(name) {
	return wrapperTypeNames.has(name);
}
// node_modules/@bufbuild/protobuf/dist/esm/create.js
var EDITION_PROTO3$1 = 999;
var EDITION_PROTO2$1 = 998;
var IMPLICIT$4 = 2;
/**
* Create a new message instance.
*
* The second argument is an optional initializer object, where all fields are
* optional.
*/
function create(schema, init) {
	if (isMessage(init, schema)) return init;
	return compiledCreate(schema)(init);
}
var compiledCreates = /* @__PURE__ */ new WeakMap();
/**
* Return the compiled create function for a message, compiling it on first use. */
function compiledCreate(desc) {
	let compiled = compiledCreates.get(desc);
	if (compiled === void 0) {
		compiled = compileCreate(desc);
		compiledCreates.set(desc, compiled);
	}
	return compiled;
}
/** Singular field: scalar, enum, or message. */
var INIT_SINGULAR = 0;
/** List field: a zero message has a fresh empty array. */
var INIT_LIST = 1;
/** Map field: a zero message has a fresh empty object. */
var INIT_MAP = 2;
/** Oneof group: the ADT is always stored, cases convert by case name. */
var INIT_ONEOF = 3;
function compileCreate(desc) {
	const typeName = desc.typeName;
	const { properties, prototype } = compileInitMessage(desc);
	return (init) => {
		let message;
		if (prototype !== void 0) {
			message = Object.create(prototype);
			message.$typeName = typeName;
		} else message = { $typeName: typeName };
		for (let i = 0; i < properties.length; i++) {
			const property = properties[i];
			const name = property.name;
			const initValue = init === null || init === void 0 ? void 0 : init[name];
			switch (property.kind) {
				case INIT_SINGULAR:
					if (initValue != null) message[name] = property.convert !== void 0 ? property.convert(initValue) : initValue;
					else if (property.constant !== void 0) message[name] = property.constant;
					break;
				case INIT_LIST:
					message[name] = property.convert !== void 0 && Array.isArray(initValue) ? initValue.map(property.convert) : initValue !== null && initValue !== void 0 ? initValue : [];
					break;
				case INIT_MAP:
					if (property.convert === void 0 || !isObject(initValue)) message[name] = initValue !== null && initValue !== void 0 ? initValue : {};
					else {
						const converted = {};
						const keys = Object.keys(initValue);
						for (let k = 0; k < keys.length; k++) setOwn(converted, keys[k], property.convert(initValue[keys[k]]));
						message[name] = converted;
					}
					break;
				case INIT_ONEOF: {
					const oneofValue = initValue;
					if ((oneofValue === null || oneofValue === void 0 ? void 0 : oneofValue.case) != null) {
						const convert = property.convert.get(oneofValue.case);
						if (convert !== void 0) {
							message[name] = {
								case: oneofValue.case,
								value: convert(oneofValue.value)
							};
							break;
						}
					}
					message[name] = { case: void 0 };
					break;
				}
			}
		}
		return message;
	};
}
/**
* Classify every member once, so that creating a message is a walk over a
* compact list instead of a walk over the descriptor.
*/
function compileInitMessage(desc) {
	var _a, _b;
	const properties = [];
	const prototype = {};
	const usePrototype = needsPrototypeChain(desc);
	for (const member of desc.members) {
		const name = member.localName;
		if (member.kind == "oneof") {
			properties.push({
				name,
				kind: INIT_ONEOF,
				constant: void 0,
				convert: compileConvertOneof(member)
			});
			continue;
		}
		switch (member.fieldKind) {
			case "message":
				properties.push({
					name,
					kind: INIT_SINGULAR,
					constant: void 0,
					convert: compileConvertMessage(member)
				});
				break;
			case "list":
				properties.push({
					name,
					kind: INIT_LIST,
					constant: void 0,
					convert: member.listKind == "message" ? (_a = compileConvertMessage(member)) !== null && _a !== void 0 ? _a : ((value) => value) : member.scalar == ScalarType.BYTES ? toU8Arr : void 0
				});
				break;
			case "map":
				properties.push({
					name,
					kind: INIT_MAP,
					constant: void 0,
					convert: member.mapKind == "message" ? (_b = compileConvertMessage(member)) !== null && _b !== void 0 ? _b : ((value) => value) : member.scalar == ScalarType.BYTES ? toU8Arr : void 0
				});
				break;
			default: {
				const zeroValue = createZeroValue(member);
				properties.push({
					name,
					kind: INIT_SINGULAR,
					constant: member.presence == IMPLICIT$4 ? zeroValue : void 0,
					convert: member.fieldKind == "scalar" && member.scalar == ScalarType.BYTES ? toU8Arr : void 0
				});
				if (usePrototype) prototype[name] = zeroValue;
				break;
			}
		}
	}
	return {
		properties,
		prototype: usePrototype ? prototype : void 0
	};
}
/**
* Compile the conversion of each case of a oneof group, keyed by case name.
*/
function compileConvertOneof(oneof) {
	const converters = /* @__PURE__ */ new Map();
	for (const field of oneof.fields) {
		let convert;
		if (field.fieldKind == "message") convert = compileConvertMessage(field);
		else if (field.fieldKind == "scalar" && field.scalar == ScalarType.BYTES) convert = toU8Arr;
		converters.set(field.localName, convert !== null && convert !== void 0 ? convert : ((value) => value));
	}
	return converters;
}
/**
* Compile the conversion of an init value for a message field, a message
* list item, or a message map value. Returns undefined if values are used
* as-is.
*/
function compileConvertMessage(field) {
	if (field.fieldKind == "message" && !field.oneof && isWrapperDesc(field.message)) return field.message.fields[0].scalar == ScalarType.BYTES ? toU8Arr : void 0;
	if (field.message.typeName == "google.protobuf.Struct" && field.parent.typeName !== "google.protobuf.Value") return;
	const messageDesc = field.message;
	let compiled;
	return (value) => {
		if (!isObject(value) || isMessage(value, messageDesc)) return value;
		compiled !== null && compiled !== void 0 || (compiled = compiledCreate(messageDesc));
		return compiled(value);
	};
}
function toU8Arr(value) {
	return Array.isArray(value) ? new Uint8Array(value) : value;
}
/**
* Do we need the prototype chain to track field presence?
*/
function needsPrototypeChain(desc) {
	switch (desc.file.edition) {
		case EDITION_PROTO3$1: return false;
		case EDITION_PROTO2$1: return true;
		default: return desc.fields.some((f) => f.presence != IMPLICIT$4 && f.fieldKind != "message" && !f.oneof);
	}
}
/**
* Returns the zero value for a scalar or enum field. Scalar and enum fields
* can have default values.
*/
function createZeroValue(field) {
	const defaultValue = field.getDefaultValue();
	if (defaultValue !== void 0) return field.fieldKind == "scalar" && field.longAsString ? defaultValue.toString() : defaultValue;
	return field.fieldKind == "scalar" ? scalarZeroValue(field.scalar, field.longAsString) : field.enum.values[0].number;
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/error.js
var errorNames = [
	"FieldValueInvalidError",
	"FieldListRangeError",
	"ForeignFieldError"
];
var FieldError = class extends Error {
	constructor(fieldOrOneof, message, name = "FieldValueInvalidError") {
		super(message);
		this.name = name;
		this.field = () => fieldOrOneof;
	}
};
function isFieldError(arg) {
	return arg instanceof Error && errorNames.includes(arg.name) && "field" in arg && typeof arg.field == "function";
}
// node_modules/@bufbuild/protobuf/dist/esm/wire/text-encoding.js
var te;
/**
* Protobuf-ES requires the Text Encoding API to convert UTF-8 from and to
* binary. This WHATWG API is widely available, but it is not part of the
* ECMAScript standard. This function used to be the way to supply an
* implementation on runtimes that do not provide one.
*
* It only configures the copy of the library it is imported from. To provide
* the encoding API for every copy of Protobuf-ES in an isolate, install
* `TextEncoder` (with the methods `encode` and optionally `encodeInto`) and
* `TextDecoder` (with the `fatal: true` constructor argument and the `decode`
* method) on `globalThis`.
*
* Providing `encodeUtf8Into` is optional for backwards compatibility. If it
* is omitted, we emulate it with a wrapper that calls `encodeUtf8`.
*
* Note that the Text Encoding API does not provide a way to validate UTF-8.
* Our implementation uses String.prototype.isWellFormed, and falls back
* to use encodeURIComponent().
*
* @deprecated Install `TextEncoder` and `TextDecoder` on `globalThis` instead.
*/
function configureTextEncoding(textEncoding) {
	var _a;
	te = Object.assign(Object.assign({}, textEncoding), { encodeUtf8Into: (_a = textEncoding.encodeUtf8Into) !== null && _a !== void 0 ? _a : emulateEncodeInto(textEncoding.encodeUtf8.bind(textEncoding)) });
}
function getTextEncoding() {
	if (!te) {
		const globals = globalThis;
		if (!globals.TextEncoder || !globals.TextDecoder) throw new Error("encoding API missing: install TextEncoder and TextDecoder on globalThis");
		const textEncoder = new globals.TextEncoder();
		const textDecoder = new globals.TextDecoder();
		let textDecoderStrict;
		const config = {
			encodeUtf8(text) {
				return textEncoder.encode(text);
			},
			decodeUtf8(bytes, strict) {
				if (strict) {
					if (!textDecoderStrict) textDecoderStrict = new globals.TextDecoder("utf-8", { fatal: true });
					return textDecoderStrict.decode(bytes);
				}
				return textDecoder.decode(bytes);
			},
			checkUtf8(text) {
				try {
					return true;
				} catch (_) {
					return false;
				}
			}
		};
		if (textEncoder.encodeInto) config.encodeUtf8Into = textEncoder.encodeInto.bind(textEncoder);
		const nativeStringIsWellFormed = String.prototype.isWellFormed;
		if (nativeStringIsWellFormed) config.checkUtf8 = (text) => {
			return nativeStringIsWellFormed.call(text);
		};
		configureTextEncoding(config);
	}
	return te;
}
/**
* Simplistic polyfill for encodeUtf8Into.
*
* @private
*/
function emulateEncodeInto(encodeUtf8) {
	return (text, dest) => {
		const bytes = encodeUtf8(text);
		dest.set(bytes);
		return { written: bytes.byteLength };
	};
}
// node_modules/@bufbuild/protobuf/dist/esm/wire/binary-encoding.js
/**
* Protobuf binary format wire types.
*
* A wire type provides just enough information to find the length of the
* following value.
*
* See https://developers.google.com/protocol-buffers/docs/encoding#structure
*/
var WireType;
(function(WireType) {
	/**
	* Used for int32, int64, uint32, uint64, sint32, sint64, bool, enum
	*/
	WireType[WireType["Varint"] = 0] = "Varint";
	/**
	* Used for fixed64, sfixed64, double.
	* Always 8 bytes with little-endian byte order.
	*/
	WireType[WireType["Bit64"] = 1] = "Bit64";
	/**
	* Used for string, bytes, embedded messages, packed repeated fields
	*
	* Only repeated numeric types (types which use the varint, 32-bit,
	* or 64-bit wire types) can be packed. In proto3, such fields are
	* packed by default.
	*/
	WireType[WireType["LengthDelimited"] = 2] = "LengthDelimited";
	/**
	* Start of a tag-delimited aggregate, such as a proto2 group, or a message
	* in editions with message_encoding = DELIMITED.
	*/
	WireType[WireType["StartGroup"] = 3] = "StartGroup";
	/**
	* End of a tag-delimited aggregate.
	*/
	WireType[WireType["EndGroup"] = 4] = "EndGroup";
	/**
	* Used for fixed32, sfixed32, float.
	* Always 4 bytes with little-endian byte order.
	*/
	WireType[WireType["Bit32"] = 5] = "Bit32";
})(WireType || (WireType = {}));
var BinaryWriter = class {
	constructor(encodeUtf8) {
		/**
		* Previous fork positions (the write position at the time
		* `fork()` was called).
		*/
		this.stackPos = [];
		this.encodeUtf8Into = encodeUtf8 ? emulateEncodeInto(encodeUtf8) : getTextEncoding().encodeUtf8Into;
		this.buffer = EMPTY_BUFFER;
		this.viewCache = EMPTY_VIEW;
		this.pos = 0;
	}
	ensureCapacity(size) {
		const required = this.pos + size;
		if (required > this.buffer.length) {
			let newLen = this.buffer.length || INITIAL_SIZE;
			while (newLen < required) newLen *= 2;
			const newBuf = new Uint8Array(newLen);
			if (this.pos > 0) newBuf.set(this.buffer);
			this.buffer = newBuf;
		}
	}
	/**
	* The DataView over `buffer`, rebuilt only if the buffer has grown since it
	* was last used.
	*/
	view() {
		const bytes = this.buffer;
		const view = this.viewCache;
		if (view.byteLength === bytes.byteLength) return view;
		const newView = new DataView(bytes.buffer);
		this.viewCache = newView;
		return newView;
	}
	/**
	* Return all bytes written and reset this writer.
	*/
	finish() {
		const result = this.buffer.slice(0, this.pos);
		this.pos = 0;
		this.stackPos = [];
		return result;
	}
	/**
	* Start a new fork for length-delimited data like a message
	* or a packed repeated field.
	*
	* Must be joined later with `join()`.
	*/
	fork() {
		this.stackPos.push(this.pos);
		this.ensureCapacity(DEFAULT_LEN_PREFIX_SIZE);
		this.buffer[this.pos++] = 0;
		return this;
	}
	/**
	* Join the last fork. Write its length and bytes, then
	* return to the previous state.
	*/
	join() {
		const forkPos = this.stackPos.pop();
		if (forkPos === void 0) throw new Error("invalid state, fork stack empty");
		const len = this.pos - forkPos - DEFAULT_LEN_PREFIX_SIZE;
		const lenPrefixSize = varint32Size(len);
		if (lenPrefixSize > DEFAULT_LEN_PREFIX_SIZE) {
			this.ensureCapacity(lenPrefixSize - DEFAULT_LEN_PREFIX_SIZE);
			this.buffer.copyWithin(forkPos + lenPrefixSize, forkPos + DEFAULT_LEN_PREFIX_SIZE, this.pos);
		}
		this.pos = forkPos;
		this.uint32(len);
		this.pos += len;
		return this;
	}
	/**
	* Writes a tag (field number and wire type).
	*
	* Equivalent to `uint32( (fieldNo << 3 | type) >>> 0 )`.
	*
	* Generated code should compute the tag ahead of time and call `uint32()`.
	*/
	tag(fieldNo, type) {
		return this.uint32((fieldNo << 3 | type) >>> 0);
	}
	/**
	* Write a chunk of raw bytes.
	*/
	raw(chunk) {
		this.ensureCapacity(chunk.length);
		this.buffer.set(chunk, this.pos);
		this.pos += chunk.length;
		return this;
	}
	/**
	* Write a `uint32` value, an unsigned 32 bit varint.
	*/
	uint32(value) {
		assertUInt32(value);
		this.ensureCapacity(5);
		if (value < 128) {
			this.buffer[this.pos++] = value;
			return this;
		}
		while (value > 127) {
			this.buffer[this.pos++] = value & 127 | 128;
			value >>>= 7;
		}
		this.buffer[this.pos++] = value;
		return this;
	}
	/**
	* Write a `int32` value, a signed 32 bit varint.
	*/
	int32(value) {
		assertInt32(value);
		if (value >= 0) return this.uint32(value);
		this.ensureCapacity(10);
		for (let i = 0; i < 9; i++) {
			this.buffer[this.pos++] = value & 127 | 128;
			value >>= 7;
		}
		this.buffer[this.pos++] = 1;
		return this;
	}
	/**
	* Write a `bool` value, a varint.
	*/
	bool(value) {
		this.ensureCapacity(1);
		this.buffer[this.pos++] = value ? 1 : 0;
		return this;
	}
	/**
	* Write a `bytes` value, length-delimited arbitrary data.
	*/
	bytes(value) {
		this.uint32(value.byteLength);
		return this.raw(value);
	}
	/**
	* Write a `string` value, length-delimited data converted to UTF-8 text.
	*/
	string(value) {
		if (typeof value !== "string") value = String(value);
		const len = value.length;
		if (len <= ASCII_MAX_LENGTH) {
			this.ensureCapacity(len + 1);
			const ascii = this.buffer;
			let pos = this.pos;
			ascii[pos++] = len;
			let i = 0;
			for (; i < len; i++) {
				const code = value.charCodeAt(i);
				if (code > 127) break;
				ascii[pos++] = code;
			}
			if (i == len) {
				this.pos = pos;
				return this;
			}
		}
		this.ensureCapacity(len * 3 + 5);
		const lenPrefixSizeGuess = varint32Size(len);
		const buf = this.buffer;
		const start = this.pos;
		const { written } = this.encodeUtf8Into(value, buf.subarray(start + lenPrefixSizeGuess));
		const lenPrefixSize = varint32Size(written);
		if (lenPrefixSize != lenPrefixSizeGuess) buf.copyWithin(start + lenPrefixSize, start + lenPrefixSizeGuess, start + lenPrefixSizeGuess + written);
		this.uint32(written);
		this.pos += written;
		return this;
	}
	/**
	* Write a `float` value, 32-bit floating point number.
	*/
	float(value) {
		assertFloat32(value);
		this.ensureCapacity(4);
		this.view().setFloat32(this.pos, value, true);
		this.pos += 4;
		return this;
	}
	/**
	* Write a `double` value, a 64-bit floating point number.
	*/
	double(value) {
		this.ensureCapacity(8);
		this.view().setFloat64(this.pos, value, true);
		this.pos += 8;
		return this;
	}
	/**
	* Write a `fixed32` value, an unsigned, fixed-length 32-bit integer.
	*/
	fixed32(value) {
		assertUInt32(value);
		this.ensureCapacity(4);
		this.view().setUint32(this.pos, value, true);
		this.pos += 4;
		return this;
	}
	/**
	* Write a `sfixed32` value, a signed, fixed-length 32-bit integer.
	*/
	sfixed32(value) {
		assertInt32(value);
		this.ensureCapacity(4);
		this.view().setInt32(this.pos, value, true);
		this.pos += 4;
		return this;
	}
	/**
	* Write a `sint32` value, a signed, zigzag-encoded 32-bit varint.
	*/
	sint32(value) {
		assertInt32(value);
		return this.uint32((value << 1 ^ value >> 31) >>> 0);
	}
	/**
	* Write a `sfixed64` value, a signed, fixed-length 64-bit integer.
	*/
	sfixed64(value) {
		const tc = protoInt64.enc(value);
		this.ensureCapacity(8);
		const view = this.view();
		view.setInt32(this.pos, tc.lo, true);
		view.setInt32(this.pos + 4, tc.hi, true);
		this.pos += 8;
		return this;
	}
	/**
	* Write a `fixed64` value, an unsigned, fixed-length 64 bit integer.
	*/
	fixed64(value) {
		const tc = protoInt64.uEnc(value);
		this.ensureCapacity(8);
		const view = this.view();
		view.setInt32(this.pos, tc.lo, true);
		view.setInt32(this.pos + 4, tc.hi, true);
		this.pos += 8;
		return this;
	}
	/**
	* Write a `int64` value, a signed 64-bit varint.
	*/
	int64(value) {
		const tc = protoInt64.enc(value);
		return this.writeVarint64(tc.lo, tc.hi);
	}
	/**
	* Write a `sint64` value, a signed, zig-zag-encoded 64-bit varint.
	*/
	sint64(value) {
		const tc = protoInt64.enc(value), sign = tc.hi >> 31, lo = tc.lo << 1 ^ sign, hi = (tc.hi << 1 | tc.lo >>> 31) ^ sign;
		return this.writeVarint64(lo, hi);
	}
	/**
	* Write a `uint64` value, an unsigned 64-bit varint.
	*/
	uint64(value) {
		const tc = protoInt64.uEnc(value);
		return this.writeVarint64(tc.lo, tc.hi);
	}
	/**
	* Write a 64-bit varint directly into the buffer. Accepts the value as
	* split low/high 32-bit words.
	*
	* Ported from varint64write() to avoid the intermediate number[] buffer.
	* See https://github.com/protocolbuffers/protobuf/blob/8a71927d74a4ce34efe2d8769fda198f52d20d12/js/experimental/runtime/kernel/writer.js#L344
	*/
	writeVarint64(lo, hi) {
		this.ensureCapacity(10);
		const buf = this.buffer;
		let pos = this.pos;
		for (let i = 0; i < 28; i = i + 7) {
			const shift = lo >>> i;
			const hasNext = !(shift >>> 7 == 0 && hi == 0);
			buf[pos++] = (hasNext ? shift | 128 : shift) & 255;
			if (!hasNext) {
				this.pos = pos;
				return this;
			}
		}
		const splitBits = lo >>> 28 & 15 | (hi & 7) << 4;
		const hasMoreBits = !(hi >> 3 == 0);
		buf[pos++] = (hasMoreBits ? splitBits | 128 : splitBits) & 255;
		if (!hasMoreBits) {
			this.pos = pos;
			return this;
		}
		for (let i = 3; i < 31; i = i + 7) {
			const shift = hi >>> i;
			const hasNext = !(shift >>> 7 == 0);
			buf[pos++] = (hasNext ? shift | 128 : shift) & 255;
			if (!hasNext) {
				this.pos = pos;
				return this;
			}
		}
		buf[pos++] = hi >>> 31 & 1;
		this.pos = pos;
		return this;
	}
};
/**
* Capacity of the buffer allocated by the first write..
*/
var INITIAL_SIZE = 128;
/**
* Bytes `fork()` reserves for the length prefix, betting that the payload will
* be under 128 bytes. `join()` fills them in, and widens them if the bet was
* wrong.
*/
var DEFAULT_LEN_PREFIX_SIZE = 1;
/**
* Shared empty buffer used as the initial value before the first write.
* Avoids allocating and zeroing `INITIAL_SIZE` bytes per BinaryWriter when a
* writer is only used for a tiny message (or not used at all).
*/
var EMPTY_BUFFER = /* @__PURE__ */ new Uint8Array(0);
/**
* Shared empty view, paired with `EMPTY_BUFFER`. Never written to: any
* fixed-width write first grows the buffer, which replaces this view.
*/
var EMPTY_VIEW = new DataView(EMPTY_BUFFER.buffer);
/**
* Longest string on the ASCII fast paths. Must stay below 0x80, so
* that the writer's length prefix always fits a single varint byte.
*/
var ASCII_MAX_LENGTH = 32;
/**
* Number of bytes needed to encode `value` as an unsigned 32-bit varint.
*/
function varint32Size(value) {
	if (value < 128) return 1;
	if (value < 16384) return 2;
	if (value < 2097152) return 3;
	if (value < 268435456) return 4;
	return 5;
}
var BinaryReader = class {
	constructor(buf, decodeUtf8 = getTextEncoding().decodeUtf8) {
		this.decodeUtf8 = decodeUtf8;
		this.varint64Lo = 0;
		this.varint64Hi = 0;
		this.varint64 = varint64read;
		/**
		* Read a `uint32` field, an unsigned 32 bit varint.
		*/
		this.uint32 = varint32read;
		this.buf = buf;
		this.len = buf.length;
		this.pos = 0;
		this.view = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
	}
	/**
	* Reads a tag - field number and wire type. Tags are uint32 varints; values
	* that do not fit in uint32 are rejected.
	*/
	tag() {
		const start = this.pos;
		const tag = this.uint32();
		const bytesRead = this.pos - start;
		if (bytesRead > 5 || bytesRead == 5 && this.buf[this.pos - 1] > 15) throw new Error("illegal tag: varint overflows uint32");
		const fieldNo = tag >>> 3;
		const wireType = tag & 7;
		if (fieldNo <= 0 || wireType > 5) throw new Error("illegal tag: field no " + fieldNo + " wire type " + wireType);
		return [fieldNo, wireType];
	}
	/**
	* Skip one element and return the skipped data.
	*
	* When skipping StartGroup, provide the tags field number to check for
	* matching field number in the EndGroup tag. Recursion into nested groups
	* is guarded by the `recursionLimit` argument: When the limit is reached,
	* this method throws.
	*/
	skip(wireType, fieldNo, recursionLimit = 100) {
		let start = this.pos;
		switch (wireType) {
			case WireType.Varint:
				while (this.buf[this.pos++] & 128);
				break;
			case WireType.Bit64: this.pos += 4;
			case WireType.Bit32:
				this.pos += 4;
				break;
			case WireType.LengthDelimited:
				let len = this.uint32();
				this.pos += len;
				break;
			case WireType.StartGroup:
				if (recursionLimit <= 0) throw new Error("maximum recursion depth reached");
				for (;;) {
					const [fn, wt] = this.tag();
					if (wt === WireType.EndGroup) {
						if (fieldNo !== void 0 && fn !== fieldNo) throw new Error("invalid end group tag");
						break;
					}
					this.skip(wt, fn, recursionLimit - 1);
				}
				break;
			default: throw new Error("cant skip wire type " + wireType);
		}
		this.assertBounds();
		return this.buf.subarray(start, this.pos);
	}
	/**
	* Throws error if position in byte array is out of range.
	*/
	assertBounds() {
		if (this.pos > this.len) throw new RangeError("premature EOF");
	}
	/**
	* Read a `int32` field, a signed 32 bit varint.
	*/
	int32() {
		return this.uint32() | 0;
	}
	/**
	* Read a `sint32` field, a signed, zigzag-encoded 32-bit varint.
	*/
	sint32() {
		let zze = this.uint32();
		return zze >>> 1 ^ -(zze & 1);
	}
	/**
	* Read a `int64` field, a signed 64-bit varint.
	*/
	int64() {
		this.varint64();
		return protoInt64.dec(this.varint64Lo, this.varint64Hi);
	}
	/**
	* Read a `uint64` field, an unsigned 64-bit varint.
	*/
	uint64() {
		this.varint64();
		return protoInt64.uDec(this.varint64Lo, this.varint64Hi);
	}
	/**
	* Read a `sint64` field, a signed, zig-zag-encoded 64-bit varint.
	*/
	sint64() {
		this.varint64();
		let lo = this.varint64Lo;
		let hi = this.varint64Hi;
		let s = -(lo & 1);
		lo = (lo >>> 1 | (hi & 1) << 31) ^ s;
		hi = hi >>> 1 ^ s;
		return protoInt64.dec(lo, hi);
	}
	/**
	* Read a `bool` field, a variant.
	*/
	bool() {
		const b = this.buf[this.pos];
		if (b < 128) {
			this.pos++;
			return b !== 0;
		}
		this.varint64();
		return this.varint64Lo !== 0 || this.varint64Hi !== 0;
	}
	/**
	* Read a `fixed32` field, an unsigned, fixed-length 32-bit integer.
	*/
	fixed32() {
		return this.view.getUint32((this.pos += 4) - 4, true);
	}
	/**
	* Read a `sfixed32` field, a signed, fixed-length 32-bit integer.
	*/
	sfixed32() {
		return this.view.getInt32((this.pos += 4) - 4, true);
	}
	/**
	* Read a `fixed64` field, an unsigned, fixed-length 64 bit integer.
	*/
	fixed64() {
		return protoInt64.uDec(this.sfixed32(), this.sfixed32());
	}
	/**
	* Read a `fixed64` field, a signed, fixed-length 64-bit integer.
	*/
	sfixed64() {
		return protoInt64.dec(this.sfixed32(), this.sfixed32());
	}
	/**
	* Read a `float` field, 32-bit floating point number.
	*/
	float() {
		return this.view.getFloat32((this.pos += 4) - 4, true);
	}
	/**
	* Read a `double` field, a 64-bit floating point number.
	*/
	double() {
		return this.view.getFloat64((this.pos += 8) - 8, true);
	}
	/**
	* Read a `bytes` field, length-delimited arbitrary data.
	*/
	bytes() {
		let len = this.uint32(), start = this.pos;
		this.pos += len;
		this.assertBounds();
		return this.buf.subarray(start, start + len);
	}
	/**
	* Read a `string` field, length-delimited data converted to UTF-8 text. If
	* `strict` is true, throw on invalid UTF-8 instead of substituting U+FFFD.
	*/
	string(strict) {
		const bytes = this.bytes();
		const len = bytes.length;
		if (len <= ASCII_MAX_LENGTH) {
			const codes = new Array(len);
			for (let i = 0; i < len; i++) {
				const byte = bytes[i];
				if (byte > 127) return this.decodeUtf8(bytes, strict);
				codes[i] = byte;
			}
			return String.fromCharCode.apply(String, codes);
		}
		return this.decodeUtf8(bytes, strict);
	}
};
/**
* Assert a valid signed protobuf 32-bit integer as a number or string.
*/
function assertInt32(arg) {
	if (typeof arg == "string") arg = Number(arg);
	else if (typeof arg != "number") throw new Error("invalid int32: " + typeof arg);
	if (!Number.isInteger(arg) || arg > 2147483647 || arg < -2147483648) throw new Error("invalid int32: " + arg);
}
/**
* Assert a valid unsigned protobuf 32-bit integer as a number or string.
*/
function assertUInt32(arg) {
	if (typeof arg == "string") arg = Number(arg);
	else if (typeof arg != "number") throw new Error("invalid uint32: " + typeof arg);
	if (!Number.isInteger(arg) || arg > 4294967295 || arg < 0) throw new Error("invalid uint32: " + arg);
}
/**
* Assert a valid protobuf float32 value as a number or string.
*/
function assertFloat32(arg) {
	if (typeof arg == "string") {
		const o = arg;
		arg = Number(arg);
		if (Number.isNaN(arg) && o !== "NaN") throw new Error("invalid float32: " + o);
	} else if (typeof arg != "number") throw new Error("invalid float32: " + typeof arg);
	if (!Number.isFinite(Math.fround(arg)) && Number.isFinite(arg)) throw new Error("invalid float32: " + arg);
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/reflect-check.js
/**
* Check whether the given field value is valid for the reflect API.
*/
function checkField(field, value) {
	const check = field.fieldKind == "list" ? isReflectList(value, field) : field.fieldKind == "map" ? isReflectMap(value, field) : checkSingular(field, value);
	if (check === true) return;
	let reason;
	switch (field.fieldKind) {
		case "list":
			reason = `expected ${formatReflectList(field)}, got ${formatVal(value)}`;
			break;
		case "map":
			reason = `expected ${formatReflectMap(field)}, got ${formatVal(value)}`;
			break;
		default: reason = reasonSingular(field, value, check);
	}
	return new FieldError(field, reason);
}
/**
* Check whether the given list item is valid for the reflect API.
*/
function checkListItem(field, index, value) {
	const check = checkSingular(field, value);
	if (check !== true) return new FieldError(field, `list item #${index + 1}: ${reasonSingular(field, value, check)}`);
}
/**
* Check whether the given map key and value are valid for the reflect API.
*/
function checkMapEntry(field, key, value) {
	const checkKey = checkScalarValue(field.mapKey)(key);
	if (checkKey !== true) return new FieldError(field, `invalid map key: ${reasonSingular({ scalar: field.mapKey }, key, checkKey)}`);
	const checkVal = checkSingular(field, value);
	if (checkVal !== true) return new FieldError(field, `map entry ${formatVal(key)}: ${reasonSingular(field, value, checkVal)}`);
}
function checkSingular(field, value) {
	if (field.scalar !== void 0) return checkScalarValue(field.scalar)(value);
	if (field.enum !== void 0) {
		if (field.enum.open) return checkScalarValue(ScalarType.INT32)(value);
		return field.enum.values.some((v) => v.number === value);
	}
	return isReflectMessage(value, field.message);
}
/**
* Return the check for values of the given scalar type.
*
* @private
*/
function checkScalarValue(scalar) {
	switch (scalar) {
		case ScalarType.DOUBLE: return (value) => typeof value == "number";
		case ScalarType.FLOAT: return (value) => {
			if (typeof value != "number") return false;
			if (!Number.isFinite(Math.fround(value)) && Number.isFinite(value)) return `${value.toFixed()} out of range`;
			return true;
		};
		case ScalarType.INT32:
		case ScalarType.SFIXED32:
		case ScalarType.SINT32: return (value) => {
			if (typeof value !== "number" || !Number.isInteger(value)) return false;
			if (value > 2147483647 || value < -2147483648) return `${value.toFixed()} out of range`;
			return true;
		};
		case ScalarType.FIXED32:
		case ScalarType.UINT32: return (value) => {
			if (typeof value !== "number" || !Number.isInteger(value)) return false;
			if (value > 4294967295 || value < 0) return `${value.toFixed()} out of range`;
			return true;
		};
		case ScalarType.BOOL: return (value) => typeof value == "boolean";
		case ScalarType.STRING: return (value) => {
			if (typeof value != "string") return false;
			return getTextEncoding().checkUtf8(value) || "invalid UTF8";
		};
		case ScalarType.BYTES: return (value) => value instanceof Uint8Array;
		case ScalarType.INT64:
		case ScalarType.SFIXED64:
		case ScalarType.SINT64: return (value) => {
			if (typeof value == "bigint" || typeof value == "number" || typeof value == "string" && value.length > 0) try {
				protoInt64.parse(value);
				return true;
			} catch (_) {
				return `${value} out of range`;
			}
			return false;
		};
		case ScalarType.FIXED64:
		case ScalarType.UINT64: return (value) => {
			if (typeof value == "bigint" || typeof value == "number" || typeof value == "string" && value.length > 0) try {
				protoInt64.uParse(value);
				return true;
			} catch (_) {
				return `${value} out of range`;
			}
			return false;
		};
	}
}
/**
* Format the reason why a value is invalid for a singular field.
*
* @private
*/
function reasonSingular(field, val, details) {
	details = typeof details == "string" ? `: ${details}` : `, got ${formatVal(val)}`;
	if (field.scalar !== void 0) return `expected ${scalarTypeDescription(field.scalar)}` + details;
	if (field.enum !== void 0) return `expected ${field.enum.toString()}` + details;
	return `expected ${formatReflectMessage(field.message)}` + details;
}
function formatVal(val) {
	switch (typeof val) {
		case "object":
			if (val === null) return "null";
			if (val instanceof Uint8Array) return `Uint8Array(${val.length})`;
			if (Array.isArray(val)) return `Array(${val.length})`;
			if (isReflectList(val)) return formatReflectList(val.field());
			if (isReflectMap(val)) return formatReflectMap(val.field());
			if (isReflectMessage(val)) return formatReflectMessage(val.desc);
			if (isMessage(val)) return `message ${val.$typeName}`;
			return "object";
		case "string": return val.length > 30 ? "string" : `"${val.split("\"").join("\\\"")}"`;
		case "boolean": return String(val);
		case "number": return String(val);
		case "bigint": return String(val) + "n";
		default: return typeof val;
	}
}
function formatReflectMessage(desc) {
	return `ReflectMessage (${desc.typeName})`;
}
function formatReflectList(field) {
	switch (field.listKind) {
		case "message": return `ReflectList (${field.message.toString()})`;
		case "enum": return `ReflectList (${field.enum.toString()})`;
		case "scalar": return `ReflectList (${ScalarType[field.scalar]})`;
	}
}
function formatReflectMap(field) {
	switch (field.mapKind) {
		case "message": return `ReflectMap (${ScalarType[field.mapKey]}, ${field.message.toString()})`;
		case "enum": return `ReflectMap (${ScalarType[field.mapKey]}, ${field.enum.toString()})`;
		case "scalar": return `ReflectMap (${ScalarType[field.mapKey]}, ${ScalarType[field.scalar]})`;
	}
}
function scalarTypeDescription(scalar) {
	switch (scalar) {
		case ScalarType.STRING: return "string";
		case ScalarType.BOOL: return "boolean";
		case ScalarType.INT64:
		case ScalarType.SINT64:
		case ScalarType.SFIXED64: return "bigint (int64)";
		case ScalarType.UINT64:
		case ScalarType.FIXED64: return "bigint (uint64)";
		case ScalarType.BYTES: return "Uint8Array";
		case ScalarType.DOUBLE: return "number (float64)";
		case ScalarType.FLOAT: return "number (float32)";
		case ScalarType.FIXED32:
		case ScalarType.UINT32: return "number (uint32)";
		case ScalarType.INT32:
		case ScalarType.SFIXED32:
		case ScalarType.SINT32: return "number (int32)";
	}
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/message.js
var NULL_VALUE = 0;
/**
* Return the conversions between the local representation of the field
* value and the message it represents.
*
* @private
*/
function localMessageMapper(field) {
	if (usesJsonRepresentation(field)) return {
		toMessage: (local) => wktStructToReflect(local),
		toLocal: (message) => wktStructToLocal(message)
	};
	if (field.fieldKind == "message" && !field.oneof && isWrapperDesc(field.message)) {
		const wrapperDesc = field.message;
		const valueLocalName = wrapperDesc.fields[0].localName;
		return {
			toMessage: (local) => {
				const message = create(wrapperDesc);
				if (local !== void 0) message[valueLocalName] = local;
				return message;
			},
			toLocal: (message) => message[valueLocalName]
		};
	}
	const childDesc = field.message;
	return {
		toMessage: (local) => local === void 0 ? create(childDesc) : local,
		toLocal: (message) => message
	};
}
/**
* Returns true if values of this field are stored as JsonValue instead of
* a message: google.protobuf.Struct is represented with JsonObject when
* used in a field, except when used in google.protobuf.Value.
*/
function usesJsonRepresentation(field) {
	return field.message.typeName == "google.protobuf.Struct" && field.parent.typeName != "google.protobuf.Value";
}
/**
* Convert the JsonValue representation of a google.protobuf.Struct to the
* message representation.
*
* @private
*/
function wktStructToReflect(json) {
	const struct = {
		$typeName: "google.protobuf.Struct",
		fields: {}
	};
	if (isObject(json)) for (const k of Object.keys(json)) setOwn(struct.fields, k, wktValueToReflect(json[k]));
	return struct;
}
/**
* Convert a google.protobuf.Struct message to its JsonValue representation.
*
* @private
*/
function wktStructToLocal(val) {
	const json = {};
	for (const k of Object.keys(val.fields)) setOwn(json, k, wktValueToLocal(val.fields[k]));
	return json;
}
function wktValueToLocal(val) {
	switch (val.kind.case) {
		case "structValue": return wktStructToLocal(val.kind.value);
		case "listValue": return val.kind.value.values.map(wktValueToLocal);
		case "nullValue":
		case void 0: return null;
		default: return val.kind.value;
	}
}
function wktValueToReflect(json) {
	const value = {
		$typeName: "google.protobuf.Value",
		kind: { case: void 0 }
	};
	switch (typeof json) {
		case "number":
			value.kind = {
				case: "numberValue",
				value: json
			};
			break;
		case "string":
			value.kind = {
				case: "stringValue",
				value: json
			};
			break;
		case "boolean":
			value.kind = {
				case: "boolValue",
				value: json
			};
			break;
		case "object": if (json === null) value.kind = {
			case: "nullValue",
			value: NULL_VALUE
		};
		else if (Array.isArray(json)) {
			const listValue = {
				$typeName: "google.protobuf.ListValue",
				values: []
			};
			if (Array.isArray(json)) for (const e of json) listValue.values.push(wktValueToReflect(e));
			value.kind = {
				case: "listValue",
				value: listValue
			};
		} else value.kind = {
			case: "structValue",
			value: wktStructToReflect(json)
		};
	}
	return value;
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/reflect.js
/**
* Create a ReflectMessage.
*/
function reflect(messageDesc, message, check = true) {
	return new ReflectMessageImpl(messageDesc, message, check);
}
var messageSortedFields = /* @__PURE__ */ new WeakMap();
var ReflectMessageImpl = class {
	get sortedFields() {
		const cached = messageSortedFields.get(this.desc);
		if (cached) return cached;
		const sortedFields = this.desc.fields.concat().sort((a, b) => a.number - b.number);
		messageSortedFields.set(this.desc, sortedFields);
		return sortedFields;
	}
	constructor(messageDesc, message, check = true) {
		this.lists = /* @__PURE__ */ new Map();
		this.maps = /* @__PURE__ */ new Map();
		this.check = check;
		this.desc = messageDesc;
		this.message = this[unsafeLocal] = message !== null && message !== void 0 ? message : create(messageDesc);
		this.fields = messageDesc.fields;
		this.oneofs = messageDesc.oneofs;
		this.members = messageDesc.members;
	}
	findNumber(number) {
		if (!this._fieldsByNumber) this._fieldsByNumber = new Map(this.desc.fields.map((f) => [f.number, f]));
		return this._fieldsByNumber.get(number);
	}
	oneofCase(oneof) {
		assertOwn(this.message, oneof);
		return unsafeOneofCase(this.message, oneof);
	}
	isSet(field) {
		assertOwn(this.message, field);
		return unsafeIsSet(this.message, field);
	}
	clear(field) {
		assertOwn(this.message, field);
		unsafeClear(this.message, field);
	}
	get(field) {
		assertOwn(this.message, field);
		const value = unsafeGet(this.message, field);
		switch (field.fieldKind) {
			case "list":
				let list = this.lists.get(field);
				if (!list || list[unsafeLocal] !== value) this.lists.set(field, list = new ReflectListImpl(field, value, this.check));
				return list;
			case "map":
				let map = this.maps.get(field);
				if (!map || map[unsafeLocal] !== value) this.maps.set(field, map = new ReflectMapImpl(field, value, this.check));
				return map;
			case "message": return messageToReflect(field, value, this.check);
			case "scalar": return value === void 0 ? scalarZeroValue(field.scalar, false) : longToReflect(field, value);
			case "enum": return value !== null && value !== void 0 ? value : field.enum.values[0].number;
		}
	}
	set(field, value) {
		assertOwn(this.message, field);
		if (this.check) {
			const err = checkField(field, value);
			if (err) throw err;
		}
		let local;
		if (field.fieldKind == "message") local = messageToLocal(field, value);
		else if (isReflectMap(value) || isReflectList(value)) local = value[unsafeLocal];
		else local = longToLocal(field, value);
		unsafeSet(this.message, field, local);
	}
	getUnknown() {
		return this.message.$unknown;
	}
	setUnknown(value) {
		this.message.$unknown = value;
	}
};
function assertOwn(owner, member) {
	if (member.parent.typeName !== owner.$typeName) throw new FieldError(member, `cannot use ${member.toString()} with message ${owner.$typeName}`, "ForeignFieldError");
}
var ReflectListImpl = class {
	field() {
		return this._field;
	}
	get size() {
		return this._arr.length;
	}
	constructor(field, unsafeInput, check) {
		this._field = field;
		this._arr = this[unsafeLocal] = unsafeInput;
		this.check = check;
	}
	get(index) {
		const item = this._arr[index];
		return item === void 0 ? void 0 : listItemToReflect(this._field, item, this.check);
	}
	set(index, item) {
		if (index < 0 || index >= this._arr.length) throw new FieldError(this._field, `list item #${index + 1}: out of range`);
		if (this.check) {
			const err = checkListItem(this._field, index, item);
			if (err) throw err;
		}
		this._arr[index] = listItemToLocal(this._field, item);
	}
	add(item) {
		if (this.check) {
			const err = checkListItem(this._field, this._arr.length, item);
			if (err) throw err;
		}
		this._arr.push(listItemToLocal(this._field, item));
	}
	clear() {
		this._arr.splice(0, this._arr.length);
	}
	[Symbol.iterator]() {
		return this.values();
	}
	keys() {
		return this._arr.keys();
	}
	*values() {
		for (const item of this._arr) yield listItemToReflect(this._field, item, this.check);
	}
	*entries() {
		for (let i = 0; i < this._arr.length; i++) yield [i, listItemToReflect(this._field, this._arr[i], this.check)];
	}
};
var ReflectMapImpl = class {
	constructor(field, unsafeInput, check = true) {
		this.obj = this[unsafeLocal] = unsafeInput !== null && unsafeInput !== void 0 ? unsafeInput : {};
		this.check = check;
		this._field = field;
	}
	field() {
		return this._field;
	}
	set(key, value) {
		if (this.check) {
			const err = checkMapEntry(this._field, key, value);
			if (err) throw err;
		}
		setOwn(this.obj, mapKeyToLocal(key), mapValueToLocal(this._field, value));
		return this;
	}
	delete(key) {
		const k = mapKeyToLocal(key);
		const has = Object.prototype.hasOwnProperty.call(this.obj, k);
		if (has) delete this.obj[k];
		return has;
	}
	clear() {
		for (const key of Object.keys(this.obj)) delete this.obj[key];
	}
	get(key) {
		let val = getOwn(this.obj, mapKeyToLocal(key));
		if (val !== void 0) val = mapValueToReflect(this._field, val, this.check);
		return val;
	}
	has(key) {
		return Object.prototype.hasOwnProperty.call(this.obj, mapKeyToLocal(key));
	}
	*keys() {
		for (const objKey of Object.keys(this.obj)) yield mapKeyToReflect(objKey, this._field.mapKey);
	}
	*entries() {
		for (const objEntry of Object.entries(this.obj)) yield [mapKeyToReflect(objEntry[0], this._field.mapKey), mapValueToReflect(this._field, objEntry[1], this.check)];
	}
	[Symbol.iterator]() {
		return this.entries();
	}
	get size() {
		return Object.keys(this.obj).length;
	}
	*values() {
		for (const val of Object.values(this.obj)) yield mapValueToReflect(this._field, val, this.check);
	}
	forEach(callbackfn, thisArg) {
		for (const mapEntry of this.entries()) callbackfn.call(thisArg, mapEntry[1], mapEntry[0], this);
	}
};
function messageToLocal(field, value) {
	if (!isReflectMessage(value)) return value;
	if (isWrapper(value.message) && !field.oneof && field.fieldKind == "message") return value.message.value;
	if (value.desc.typeName == "google.protobuf.Struct" && field.parent.typeName != "google.protobuf.Value") return wktStructToLocal(value.message);
	return value.message;
}
function messageToReflect(field, value, check) {
	if (value !== void 0) {
		if (isWrapperDesc(field.message) && !field.oneof && field.fieldKind == "message") value = {
			$typeName: field.message.typeName,
			value: longToReflect(field.message.fields[0], value)
		};
		else if (field.message.typeName == "google.protobuf.Struct" && field.parent.typeName != "google.protobuf.Value" && isObject(value)) value = wktStructToReflect(value);
	}
	return new ReflectMessageImpl(field.message, value, check);
}
function listItemToLocal(field, value) {
	if (field.listKind == "message") return messageToLocal(field, value);
	return longToLocal(field, value);
}
function listItemToReflect(field, value, check) {
	if (field.listKind == "message") return messageToReflect(field, value, check);
	return longToReflect(field, value);
}
function mapValueToLocal(field, value) {
	if (field.mapKind == "message") return messageToLocal(field, value);
	return longToLocal(field, value);
}
function mapValueToReflect(field, value, check) {
	if (field.mapKind == "message") return messageToReflect(field, value, check);
	return value;
}
function mapKeyToLocal(key) {
	return typeof key == "string" || typeof key == "number" ? key : String(key);
}
/**
* Converts a map key (any scalar value except float, double, or bytes) from its
* representation in a message (string or number, the only possible object key
* types) to the closest possible type in ECMAScript.
*/
function mapKeyToReflect(key, type) {
	switch (type) {
		case ScalarType.STRING: return key;
		case ScalarType.INT32:
		case ScalarType.FIXED32:
		case ScalarType.UINT32:
		case ScalarType.SFIXED32:
		case ScalarType.SINT32: {
			const n = Number.parseInt(key);
			if (Number.isFinite(n)) return n;
			break;
		}
		case ScalarType.BOOL:
			switch (key) {
				case "true": return true;
				case "false": return false;
			}
			break;
		case ScalarType.UINT64:
		case ScalarType.FIXED64:
			try {
				return protoInt64.uParse(key);
			} catch (_a) {}
			break;
		default: try {
			return protoInt64.parse(key);
		} catch (_b) {}
	}
	return key;
}
function longToReflect(field, value) {
	switch (field.scalar) {
		case ScalarType.INT64:
		case ScalarType.SFIXED64:
		case ScalarType.SINT64:
			if ("longAsString" in field && field.longAsString && typeof value == "string") value = protoInt64.parse(value);
			break;
		case ScalarType.FIXED64:
		case ScalarType.UINT64: if ("longAsString" in field && field.longAsString && typeof value == "string") value = protoInt64.uParse(value);
	}
	return value;
}
function longToLocal(field, value) {
	switch (field.scalar) {
		case ScalarType.INT64:
		case ScalarType.SFIXED64:
		case ScalarType.SINT64:
			if ("longAsString" in field && field.longAsString) value = String(value);
			else if (typeof value == "string" || typeof value == "number") value = protoInt64.parse(value);
			break;
		case ScalarType.FIXED64:
		case ScalarType.UINT64: if ("longAsString" in field && field.longAsString) value = String(value);
		else if (typeof value == "string" || typeof value == "number") value = protoInt64.uParse(value);
	}
	return value;
}
// node_modules/@bufbuild/protobuf/dist/esm/wire/base64-encoding.js
var nativeSetFromBase64 = Uint8Array.prototype.setFromBase64;
/**
* Decodes a base64 string to a byte array.
*
* - ignores white-space, including line breaks and tabs
* - allows inner padding (can decode concatenated base64 strings)
* - does not require padding
* - understands base64url encoding:
*   "-" instead of "+",
*   "_" instead of "/",
*   no padding
*/
function base64Decode(base64Str) {
	const len = base64Str.length;
	let size = len - (len + 3 >> 2);
	if ((len & 3) == 0 && base64Str[len - 1] == "=") size -= base64Str[len - 2] == "=" ? 2 : 1;
	const bytes = new Uint8Array(size);
	let written = -1;
	if (nativeSetFromBase64) try {
		const result = nativeSetFromBase64.call(bytes, base64Str);
		if (result.read == len) written = result.written;
	} catch (_a) {}
	if (written < 0) written = setFromBase64(bytes, base64Str);
	return written == size ? bytes : bytes.subarray(0, written);
}
/** Writes into `bytes` from index 0 and returns the number of bytes written. */
function setFromBase64(bytes, base64Str) {
	const table = getDecodeTable();
	let bytePos = 0, groupPos = 0, b, p = 0;
	for (let i = 0; i < base64Str.length; i++) {
		b = table[base64Str.charCodeAt(i)];
		if (b === void 0) switch (base64Str[i]) {
			case "=": groupPos = 0;
			case "\n":
			case "\r":
			case "	":
			case " ": continue;
			default: throw Error("invalid base64 string");
		}
		switch (groupPos) {
			case 0:
				p = b;
				groupPos = 1;
				break;
			case 1:
				bytes[bytePos++] = p << 2 | (b & 48) >> 4;
				p = b;
				groupPos = 2;
				break;
			case 2:
				bytes[bytePos++] = (p & 15) << 4 | (b & 60) >> 2;
				p = b;
				groupPos = 3;
				break;
			case 3:
				bytes[bytePos++] = (p & 3) << 6 | b;
				groupPos = 0;
		}
	}
	if (groupPos == 1) throw Error("invalid base64 string");
	return bytePos;
}
var nativeToBase64 = Uint8Array.prototype.toBase64;
var toBase64OptionsMap = {
	std: {
		alphabet: "base64",
		omitPadding: false
	},
	std_raw: {
		alphabet: "base64",
		omitPadding: true
	},
	url: {
		alphabet: "base64url",
		omitPadding: true
	}
};
/**
* Encode a byte array to a base64 string.
*
* By default, this function uses the standard base64 encoding with padding.
*
* To encode without padding, use encoding = "std_raw".
*
* To encode with the URL encoding, use encoding = "url", which replaces the
* characters +/ by their URL-safe counterparts -_, and omits padding.
*/
function base64Encode(bytes, encoding = "std") {
	if (nativeToBase64) return nativeToBase64.call(bytes, toBase64OptionsMap[encoding]);
	const table = getEncodeTable(encoding);
	const pad = encoding == "std";
	let base64 = "", groupPos = 0, b, p = 0;
	for (let i = 0; i < bytes.length; i++) {
		b = bytes[i];
		switch (groupPos) {
			case 0:
				base64 += table[b >> 2];
				p = (b & 3) << 4;
				groupPos = 1;
				break;
			case 1:
				base64 += table[p | b >> 4];
				p = (b & 15) << 2;
				groupPos = 2;
				break;
			case 2:
				base64 += table[p | b >> 6];
				base64 += table[b & 63];
				groupPos = 0;
		}
	}
	if (groupPos) {
		base64 += table[p];
		if (pad) {
			base64 += "=";
			if (groupPos == 1) base64 += "=";
		}
	}
	return base64;
}
var encodeTableStd;
var encodeTableUrl;
var decodeTable;
function getEncodeTable(encoding) {
	if (!encodeTableStd) {
		encodeTableStd = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".split("");
		encodeTableUrl = encodeTableStd.slice(0, -2).concat("-", "_");
	}
	return encoding == "url" ? encodeTableUrl : encodeTableStd;
}
function getDecodeTable() {
	if (!decodeTable) {
		decodeTable = [];
		const encodeTable = getEncodeTable("std");
		for (let i = 0; i < encodeTable.length; i++) decodeTable[encodeTable[i].charCodeAt(0)] = i;
		decodeTable["-".charCodeAt(0)] = encodeTable.indexOf("+");
		decodeTable["_".charCodeAt(0)] = encodeTable.indexOf("/");
	}
	return decodeTable;
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/names.js
/**
* Converts snake_case to protoCamelCase according to the convention
* used by protoc to convert a field name to a JSON name.
*
* See https://protobuf.com/docs/language-spec#default-json-names
*
* The function protoSnakeCase provides the reverse.
*/
function protoCamelCase(snakeCase) {
	let capNext = false;
	const b = [];
	for (let i = 0; i < snakeCase.length; i++) {
		let c = snakeCase.charAt(i);
		switch (c) {
			case "_":
				capNext = true;
				break;
			case "0":
			case "1":
			case "2":
			case "3":
			case "4":
			case "5":
			case "6":
			case "7":
			case "8":
			case "9":
				b.push(c);
				capNext = false;
				break;
			default:
				if (capNext) {
					capNext = false;
					c = c.toUpperCase();
				}
				b.push(c);
		}
	}
	return b.join("");
}
/**
* Converts protoCamelCase to snake_case.
*
* This function is the reverse of function protoCamelCase. Note that some names
* are not reversible - for example, "foo__bar" -> "fooBar" -> "foo_bar".
*/
function protoSnakeCase(lowerCamelCase) {
	return lowerCamelCase.replace(/[A-Z]/g, (letter) => "_" + letter.toLowerCase());
}
/**
* Names that cannot be used for object properties because they are reserved
* by built-in JavaScript properties.
*/
var reservedObjectProperties = /* @__PURE__ */ new Set([
	"constructor",
	"toString",
	"toJSON",
	"valueOf"
]);
/**
* Escapes names that are reserved for ECMAScript built-in object properties.
*
* Also see safeIdentifier() from @bufbuild/protoplugin.
*/
function safeObjectProperty(name) {
	return reservedObjectProperties.has(name) ? name + "$" : name;
}
// node_modules/@bufbuild/protobuf/dist/esm/codegenv2/restore-json-names.js
/**
* @private
*/
function restoreJsonNames(message) {
	for (const f of message.field) if (!unsafeIsSetExplicit(f, "jsonName")) f.jsonName = protoCamelCase(f.name);
	message.nestedType.forEach(restoreJsonNames);
}
// node_modules/@bufbuild/protobuf/dist/esm/wire/text-format.js
/**
* Parse an enum value from the Protobuf text format.
*
* @private
*/
function parseTextFormatEnumValue(descEnum, value) {
	const enumValue = descEnum.values.find((v) => v.name === value);
	if (!enumValue) throw new Error(`cannot parse ${descEnum} default value: ${value}`);
	return enumValue.number;
}
/**
* Parse a scalar value from the Protobuf text format.
*
* @private
*/
function parseTextFormatScalarValue(type, value) {
	switch (type) {
		case ScalarType.STRING: return value;
		case ScalarType.BYTES: {
			const u = unescapeBytesDefaultValue(value);
			if (u === false) throw new Error(`cannot parse ${ScalarType[type]} default value: ${value}`);
			return u;
		}
		case ScalarType.INT64:
		case ScalarType.SFIXED64:
		case ScalarType.SINT64: return protoInt64.parse(value);
		case ScalarType.UINT64:
		case ScalarType.FIXED64: return protoInt64.uParse(value);
		case ScalarType.DOUBLE:
		case ScalarType.FLOAT: switch (value) {
			case "inf": return Number.POSITIVE_INFINITY;
			case "-inf": return Number.NEGATIVE_INFINITY;
			case "nan": return NaN;
			default: return parseFloat(value);
		}
		case ScalarType.BOOL: return value === "true";
		case ScalarType.INT32:
		case ScalarType.UINT32:
		case ScalarType.SINT32:
		case ScalarType.FIXED32:
		case ScalarType.SFIXED32: return parseInt(value, 10);
	}
}
/**
* Parses a text-encoded default value (proto2) of a BYTES field.
*/
function unescapeBytesDefaultValue(str) {
	const b = [];
	const input = {
		tail: str,
		c: "",
		next() {
			if (this.tail.length == 0) return false;
			this.c = this.tail[0];
			this.tail = this.tail.substring(1);
			return true;
		},
		take(n) {
			if (this.tail.length >= n) {
				const r = this.tail.substring(0, n);
				this.tail = this.tail.substring(n);
				return r;
			}
			return false;
		}
	};
	while (input.next()) switch (input.c) {
		case "\\":
			if (input.next()) switch (input.c) {
				case "\\":
					b.push(input.c.charCodeAt(0));
					break;
				case "b":
					b.push(8);
					break;
				case "f":
					b.push(12);
					break;
				case "n":
					b.push(10);
					break;
				case "r":
					b.push(13);
					break;
				case "t":
					b.push(9);
					break;
				case "v":
					b.push(11);
					break;
				case "0":
				case "1":
				case "2":
				case "3":
				case "4":
				case "5":
				case "6":
				case "7": {
					const s = input.c;
					const t = input.take(2);
					if (t === false) return false;
					const n = parseInt(s + t, 8);
					if (Number.isNaN(n)) return false;
					b.push(n);
					break;
				}
				case "x": {
					const s = input.c;
					const t = input.take(2);
					if (t === false) return false;
					const n = parseInt(s + t, 16);
					if (Number.isNaN(n)) return false;
					b.push(n);
					break;
				}
				case "u": {
					const s = input.c;
					const t = input.take(4);
					if (t === false) return false;
					const n = parseInt(s + t, 16);
					if (Number.isNaN(n)) return false;
					const chunk = /* @__PURE__ */ new Uint8Array(4);
					new DataView(chunk.buffer).setInt32(0, n, true);
					b.push(chunk[0], chunk[1], chunk[2], chunk[3]);
					break;
				}
				case "U": {
					const s = input.c;
					const t = input.take(8);
					if (t === false) return false;
					const tc = protoInt64.uEnc(s + t);
					const chunk = /* @__PURE__ */ new Uint8Array(8);
					const view = new DataView(chunk.buffer);
					view.setInt32(0, tc.lo, true);
					view.setInt32(4, tc.hi, true);
					b.push(chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7]);
					break;
				}
			}
			break;
		default: b.push(input.c.charCodeAt(0));
	}
	return new Uint8Array(b);
}
// node_modules/@bufbuild/protobuf/dist/esm/reflect/nested-types.js
/**
* Iterate over all types - enumerations, extensions, services, messages -
* and enumerations, extensions and messages nested in messages.
*/
function* nestedTypes(desc) {
	switch (desc.kind) {
		case "file":
			for (const message of desc.messages) {
				yield message;
				yield* nestedTypes(message);
			}
			yield* desc.enums;
			yield* desc.services;
			yield* desc.extensions;
			break;
		case "message":
			for (const message of desc.nestedMessages) {
				yield message;
				yield* nestedTypes(message);
			}
			yield* desc.nestedEnums;
			yield* desc.nestedExtensions;
	}
}
// node_modules/@bufbuild/protobuf/dist/esm/registry.js
function createFileRegistry(...args) {
	const registry = createBaseRegistry();
	if (!args.length) return registry;
	if ("$typeName" in args[0] && args[0].$typeName == "google.protobuf.FileDescriptorSet") {
		for (const file of args[0].file) addFile(file, registry);
		return registry;
	}
	if ("$typeName" in args[0]) {
		const input = args[0];
		const resolve = args[1];
		const seen = /* @__PURE__ */ new Set();
		function recurseDeps(file) {
			const deps = [];
			for (const protoFileName of file.dependency) {
				if (registry.getFile(protoFileName) != void 0) continue;
				if (seen.has(protoFileName)) continue;
				const dep = resolve(protoFileName);
				if (!dep) throw new Error(`Unable to resolve ${protoFileName}, imported by ${file.name}`);
				if ("kind" in dep) registry.addFile(dep, false, true);
				else {
					seen.add(dep.name);
					deps.push(dep);
				}
			}
			return deps.concat(...deps.map(recurseDeps));
		}
		for (const file of [input, ...recurseDeps(input)].reverse()) addFile(file, registry);
	} else for (const fileReg of args) for (const file of fileReg.files) registry.addFile(file);
	return registry;
}
/**
* @private
*/
function createBaseRegistry() {
	const types = /* @__PURE__ */ new Map();
	const extendees = /* @__PURE__ */ new Map();
	const files = /* @__PURE__ */ new Map();
	return {
		kind: "registry",
		types,
		extendees,
		[Symbol.iterator]() {
			return types.values();
		},
		get files() {
			return files.values();
		},
		addFile(file, skipTypes, withDeps) {
			files.set(file.proto.name, file);
			if (!skipTypes) for (const type of nestedTypes(file)) this.add(type);
			if (withDeps) for (const f of file.dependencies) this.addFile(f, skipTypes, withDeps);
		},
		add(desc) {
			if (desc.kind == "extension") {
				let numberToExt = extendees.get(desc.extendee.typeName);
				if (!numberToExt) extendees.set(desc.extendee.typeName, numberToExt = /* @__PURE__ */ new Map());
				numberToExt.set(desc.number, desc);
			}
			types.set(desc.typeName, desc);
		},
		get(typeName) {
			return types.get(typeName);
		},
		getFile(fileName) {
			return files.get(fileName);
		},
		getMessage(typeName) {
			const t = types.get(typeName);
			return (t === null || t === void 0 ? void 0 : t.kind) == "message" ? t : void 0;
		},
		getEnum(typeName) {
			const t = types.get(typeName);
			return (t === null || t === void 0 ? void 0 : t.kind) == "enum" ? t : void 0;
		},
		getExtension(typeName) {
			const t = types.get(typeName);
			return (t === null || t === void 0 ? void 0 : t.kind) == "extension" ? t : void 0;
		},
		getExtensionFor(extendee, no) {
			var _a;
			return (_a = extendees.get(extendee.typeName)) === null || _a === void 0 ? void 0 : _a.get(no);
		},
		getService(typeName) {
			const t = types.get(typeName);
			return (t === null || t === void 0 ? void 0 : t.kind) == "service" ? t : void 0;
		}
	};
}
var EDITION_PROTO2 = 998;
var EDITION_PROTO3 = 999;
var EDITION_UNSTABLE = 9999;
var TYPE_STRING = 9;
var TYPE_GROUP = 10;
var TYPE_MESSAGE = 11;
var TYPE_BYTES = 12;
var TYPE_ENUM = 14;
var LABEL_REPEATED = 3;
var LABEL_REQUIRED = 2;
var JS_STRING = 1;
var IDEMPOTENCY_UNKNOWN = 0;
var EXPLICIT = 1;
var IMPLICIT$3 = 2;
var LEGACY_REQUIRED$2 = 3;
var PACKED = 1;
var DELIMITED = 2;
var OPEN = 1;
var VERIFY = 2;
var maximumEdition = 1002;
var featureDefaults = {
	998: {
		fieldPresence: 1,
		enumType: 2,
		repeatedFieldEncoding: 2,
		utf8Validation: 3,
		messageEncoding: 1,
		jsonFormat: 2,
		enforceNamingStyle: 2,
		defaultSymbolVisibility: 1,
		enforceProtoLimits: 1
	},
	999: {
		fieldPresence: 2,
		enumType: 1,
		repeatedFieldEncoding: 1,
		utf8Validation: 2,
		messageEncoding: 1,
		jsonFormat: 1,
		enforceNamingStyle: 2,
		defaultSymbolVisibility: 1,
		enforceProtoLimits: 1
	},
	1e3: {
		fieldPresence: 1,
		enumType: 1,
		repeatedFieldEncoding: 1,
		utf8Validation: 2,
		messageEncoding: 1,
		jsonFormat: 1,
		enforceNamingStyle: 2,
		defaultSymbolVisibility: 1,
		enforceProtoLimits: 1
	},
	1001: {
		fieldPresence: 1,
		enumType: 1,
		repeatedFieldEncoding: 1,
		utf8Validation: 2,
		messageEncoding: 1,
		jsonFormat: 1,
		enforceNamingStyle: 1,
		defaultSymbolVisibility: 2,
		enforceProtoLimits: 1
	},
	1002: {
		fieldPresence: 1,
		enumType: 1,
		repeatedFieldEncoding: 1,
		utf8Validation: 2,
		messageEncoding: 1,
		jsonFormat: 1,
		enforceNamingStyle: 3,
		defaultSymbolVisibility: 4,
		enforceProtoLimits: 2
	}
};
/**
* Create a descriptor for a file, add it to the registry.
*/
function addFile(proto, reg) {
	var _a, _b;
	const file = {
		kind: "file",
		proto,
		deprecated: (_b = (_a = proto.options) === null || _a === void 0 ? void 0 : _a.deprecated) !== null && _b !== void 0 ? _b : false,
		edition: getFileEdition(proto),
		name: proto.name.replace(/\.proto$/, ""),
		dependencies: findFileDependencies(proto, reg),
		enums: [],
		messages: [],
		extensions: [],
		services: [],
		toString() {
			return `file ${proto.name}`;
		}
	};
	const mapEntriesStore = /* @__PURE__ */ new Map();
	const mapEntries = {
		get(typeName) {
			return mapEntriesStore.get(typeName);
		},
		add(desc) {
			var _a;
			assert(((_a = desc.proto.options) === null || _a === void 0 ? void 0 : _a.mapEntry) === true);
			mapEntriesStore.set(desc.typeName, desc);
		}
	};
	for (const enumProto of proto.enumType) addEnum(enumProto, file, void 0, reg);
	for (const messageProto of proto.messageType) addMessage(messageProto, file, void 0, reg, mapEntries);
	for (const serviceProto of proto.service) addService(serviceProto, file, reg);
	addExtensions(file, reg);
	for (const mapEntry of mapEntriesStore.values()) addFields(mapEntry, reg, mapEntries);
	for (const message of file.messages) {
		addFields(message, reg, mapEntries);
		addExtensions(message, reg);
	}
	reg.addFile(file, true);
}
/**
* Create descriptors for extensions, and add them to the message / file,
* and to our cart.
* Recurses into nested types.
*/
function addExtensions(desc, reg) {
	switch (desc.kind) {
		case "file":
			for (const proto of desc.proto.extension) {
				const ext = newField(proto, desc, reg);
				desc.extensions.push(ext);
				reg.add(ext);
			}
			break;
		case "message":
			for (const proto of desc.proto.extension) {
				const ext = newField(proto, desc, reg);
				desc.nestedExtensions.push(ext);
				reg.add(ext);
			}
			for (const message of desc.nestedMessages) addExtensions(message, reg);
	}
}
/**
* Create descriptors for fields and oneof groups, and add them to the message.
* Recurses into nested types.
*/
function addFields(message, reg, mapEntries) {
	const allOneofs = message.proto.oneofDecl.map((proto) => newOneof(proto, message));
	const oneofsSeen = /* @__PURE__ */ new Set();
	for (const proto of message.proto.field) {
		const oneof = findOneof(proto, allOneofs);
		const field = newField(proto, message, reg, oneof, mapEntries);
		message.fields.push(field);
		message.field[field.localName] = field;
		if (oneof === void 0) message.members.push(field);
		else {
			oneof.fields.push(field);
			if (!oneofsSeen.has(oneof)) {
				oneofsSeen.add(oneof);
				message.members.push(oneof);
			}
		}
	}
	for (const oneof of allOneofs.filter((o) => oneofsSeen.has(o))) message.oneofs.push(oneof);
	for (const child of message.nestedMessages) addFields(child, reg, mapEntries);
}
/**
* Create a descriptor for an enumeration, and add it our cart and to the
* parent type, if any.
*/
function addEnum(proto, file, parent, reg) {
	var _a, _b, _c, _d, _e, _f;
	const sharedPrefix = findEnumSharedPrefix(proto.name, proto.value);
	const desc = {
		kind: "enum",
		proto,
		deprecated: (_b = (_a = proto.options) === null || _a === void 0 ? void 0 : _a.deprecated) !== null && _b !== void 0 ? _b : false,
		file,
		parent,
		open: true,
		name: proto.name,
		typeName: makeTypeName(proto, parent, file),
		value: {},
		values: [],
		sharedPrefix,
		toString() {
			return `enum ${this.typeName}`;
		}
	};
	desc.open = isEnumOpen(desc);
	reg.add(desc);
	for (const p of proto.value) {
		const name = p.name;
		desc.values.push(desc.value[p.number] = {
			kind: "enum_value",
			proto: p,
			deprecated: (_d = (_c = p.options) === null || _c === void 0 ? void 0 : _c.deprecated) !== null && _d !== void 0 ? _d : false,
			parent: desc,
			name,
			localName: safeObjectProperty(sharedPrefix == void 0 ? name : name.substring(sharedPrefix.length)),
			number: p.number,
			jsonName: (_e = findEnumValueJsonName(p)) !== null && _e !== void 0 ? _e : name,
			toString() {
				return `enum value ${desc.typeName}.${name}`;
			}
		});
	}
	((_f = parent === null || parent === void 0 ? void 0 : parent.nestedEnums) !== null && _f !== void 0 ? _f : file.enums).push(desc);
}
/**
* Create a descriptor for a message, including nested types, and add it to our
* cart. Note that this does not create descriptors fields.
*/
function addMessage(proto, file, parent, reg, mapEntries) {
	var _a, _b, _c, _d;
	const desc = {
		kind: "message",
		proto,
		deprecated: (_b = (_a = proto.options) === null || _a === void 0 ? void 0 : _a.deprecated) !== null && _b !== void 0 ? _b : false,
		file,
		parent,
		name: proto.name,
		typeName: makeTypeName(proto, parent, file),
		fields: [],
		field: {},
		oneofs: [],
		members: [],
		nestedEnums: [],
		nestedMessages: [],
		nestedExtensions: [],
		toString() {
			return `message ${this.typeName}`;
		}
	};
	if (((_c = proto.options) === null || _c === void 0 ? void 0 : _c.mapEntry) === true) mapEntries.add(desc);
	else {
		((_d = parent === null || parent === void 0 ? void 0 : parent.nestedMessages) !== null && _d !== void 0 ? _d : file.messages).push(desc);
		reg.add(desc);
	}
	for (const enumProto of proto.enumType) addEnum(enumProto, file, desc, reg);
	for (const messageProto of proto.nestedType) addMessage(messageProto, file, desc, reg, mapEntries);
}
/**
* Create a descriptor for a service, including methods, and add it to our
* cart.
*/
function addService(proto, file, reg) {
	var _a, _b;
	const desc = {
		kind: "service",
		proto,
		deprecated: (_b = (_a = proto.options) === null || _a === void 0 ? void 0 : _a.deprecated) !== null && _b !== void 0 ? _b : false,
		file,
		name: proto.name,
		typeName: makeTypeName(proto, void 0, file),
		methods: [],
		method: {},
		toString() {
			return `service ${this.typeName}`;
		}
	};
	file.services.push(desc);
	reg.add(desc);
	for (const methodProto of proto.method) {
		const method = newMethod(methodProto, desc, reg);
		desc.methods.push(method);
		desc.method[method.localName] = method;
	}
}
/**
* Create a descriptor for a method.
*/
function newMethod(proto, parent, reg) {
	var _a, _b, _c, _d;
	let methodKind;
	if (proto.clientStreaming && proto.serverStreaming) methodKind = "bidi_streaming";
	else if (proto.clientStreaming) methodKind = "client_streaming";
	else if (proto.serverStreaming) methodKind = "server_streaming";
	else methodKind = "unary";
	const input = reg.getMessage(trimLeadingDot(proto.inputType));
	const output = reg.getMessage(trimLeadingDot(proto.outputType));
	assert(input, `invalid MethodDescriptorProto: input_type ${proto.inputType} not found`);
	assert(output, `invalid MethodDescriptorProto: output_type ${proto.inputType} not found`);
	const name = proto.name;
	return {
		kind: "rpc",
		proto,
		deprecated: (_b = (_a = proto.options) === null || _a === void 0 ? void 0 : _a.deprecated) !== null && _b !== void 0 ? _b : false,
		parent,
		name,
		localName: safeObjectProperty(name.length ? safeObjectProperty(name[0].toLowerCase() + name.substring(1)) : name),
		methodKind,
		input,
		output,
		idempotency: (_d = (_c = proto.options) === null || _c === void 0 ? void 0 : _c.idempotencyLevel) !== null && _d !== void 0 ? _d : IDEMPOTENCY_UNKNOWN,
		toString() {
			return `rpc ${parent.typeName}.${name}`;
		}
	};
}
/**
* Create a descriptor for a oneof group.
*/
function newOneof(proto, parent) {
	return {
		kind: "oneof",
		proto,
		deprecated: false,
		parent,
		fields: [],
		name: proto.name,
		localName: safeObjectProperty(protoCamelCase(proto.name)),
		toString() {
			return `oneof ${parent.typeName}.${this.name}`;
		}
	};
}
function newField(proto, parentOrFile, reg, oneof, mapEntries) {
	var _a, _b, _c;
	const isExtension = mapEntries === void 0;
	const field = {
		kind: "field",
		proto,
		deprecated: (_b = (_a = proto.options) === null || _a === void 0 ? void 0 : _a.deprecated) !== null && _b !== void 0 ? _b : false,
		name: proto.name,
		number: proto.number,
		scalar: void 0,
		message: void 0,
		enum: void 0,
		presence: getFieldPresence(proto, oneof, isExtension, parentOrFile),
		utf8Validation: isUtf8Validated(proto, parentOrFile),
		listKind: void 0,
		mapKind: void 0,
		mapKey: void 0,
		delimitedEncoding: void 0,
		packed: void 0,
		longAsString: false,
		getDefaultValue: void 0
	};
	let toStr;
	if (isExtension) {
		const file = parentOrFile.kind == "file" ? parentOrFile : parentOrFile.file;
		const parent = parentOrFile.kind == "file" ? void 0 : parentOrFile;
		const typeName = makeTypeName(proto, parent, file);
		field.kind = "extension";
		field.file = file;
		field.parent = parent;
		field.oneof = void 0;
		field.typeName = typeName;
		field.jsonName = `[${typeName}]`;
		toStr = () => `extension ${typeName}`;
		const extendee = reg.getMessage(trimLeadingDot(proto.extendee));
		assert(extendee, `invalid FieldDescriptorProto: extendee ${proto.extendee} not found`);
		field.extendee = extendee;
	} else {
		const parent = parentOrFile;
		assert(parent.kind == "message");
		field.parent = parent;
		field.oneof = oneof;
		field.localName = oneof ? protoCamelCase(proto.name) : safeObjectProperty(protoCamelCase(proto.name));
		field.jsonName = proto.jsonName;
		toStr = () => `field ${parent.typeName}.${proto.name}`;
	}
	Object.defineProperty(field, "toString", {
		value: toStr,
		writable: true,
		enumerable: true,
		configurable: true
	});
	const label = proto.label;
	const type = proto.type;
	const jstype = (_c = proto.options) === null || _c === void 0 ? void 0 : _c.jstype;
	if (label === LABEL_REPEATED) {
		const mapEntry = type == TYPE_MESSAGE ? mapEntries === null || mapEntries === void 0 ? void 0 : mapEntries.get(trimLeadingDot(proto.typeName)) : void 0;
		if (mapEntry) {
			field.fieldKind = "map";
			const { key, value } = findMapEntryFields(mapEntry);
			field.mapKey = key.scalar;
			field.mapKind = value.fieldKind;
			field.message = value.message;
			field.delimitedEncoding = false;
			field.enum = value.enum;
			field.scalar = value.scalar;
			return field;
		}
		field.fieldKind = "list";
		switch (type) {
			case TYPE_MESSAGE:
			case TYPE_GROUP:
				field.listKind = "message";
				field.message = reg.getMessage(trimLeadingDot(proto.typeName));
				assert(field.message);
				field.delimitedEncoding = isDelimitedEncoding(proto, parentOrFile);
				break;
			case TYPE_ENUM:
				field.listKind = "enum";
				field.enum = reg.getEnum(trimLeadingDot(proto.typeName));
				assert(field.enum);
				break;
			default:
				field.listKind = "scalar";
				field.scalar = type;
				field.longAsString = jstype == JS_STRING;
		}
		field.packed = isPackedField(proto, parentOrFile);
		return field;
	}
	switch (type) {
		case TYPE_MESSAGE:
		case TYPE_GROUP:
			field.fieldKind = "message";
			field.message = reg.getMessage(trimLeadingDot(proto.typeName));
			assert(field.message, `invalid FieldDescriptorProto: type_name ${proto.typeName} not found`);
			field.delimitedEncoding = isDelimitedEncoding(proto, parentOrFile);
			field.getDefaultValue = () => void 0;
			break;
		case TYPE_ENUM: {
			const enumeration = reg.getEnum(trimLeadingDot(proto.typeName));
			assert(enumeration !== void 0, `invalid FieldDescriptorProto: type_name ${proto.typeName} not found`);
			field.fieldKind = "enum";
			field.enum = reg.getEnum(trimLeadingDot(proto.typeName));
			field.getDefaultValue = () => {
				return unsafeIsSetExplicit(proto, "defaultValue") ? parseTextFormatEnumValue(enumeration, proto.defaultValue) : void 0;
			};
			break;
		}
		default:
			field.fieldKind = "scalar";
			field.scalar = type;
			field.longAsString = jstype == JS_STRING;
			field.getDefaultValue = () => {
				return unsafeIsSetExplicit(proto, "defaultValue") ? parseTextFormatScalarValue(type, proto.defaultValue) : void 0;
			};
	}
	return field;
}
/**
* Parse the "syntax" and "edition" fields, returning one of the supported
* editions.
*/
function getFileEdition(proto) {
	switch (proto.syntax) {
		case "":
		case "proto2": return EDITION_PROTO2;
		case "proto3": return EDITION_PROTO3;
		case "editions":
			if (proto.edition === EDITION_UNSTABLE) return maximumEdition;
			if (proto.edition in featureDefaults) return proto.edition;
			throw new Error(`${proto.name}: unsupported edition`);
		default: throw new Error(`${proto.name}: unsupported syntax "${proto.syntax}"`);
	}
}
/**
* Resolve dependencies of FileDescriptorProto to DescFile.
*/
function findFileDependencies(proto, reg) {
	return proto.dependency.map((wantName) => {
		const dep = reg.getFile(wantName);
		if (!dep) throw new Error(`Cannot find ${wantName}, imported by ${proto.name}`);
		return dep;
	});
}
/**
* Finds a prefix shared by enum values, for example `my_enum_` for
* `enum MyEnum {MY_ENUM_A=0; MY_ENUM_B=1;}`.
*/
function findEnumSharedPrefix(enumName, values) {
	const prefix = camelToSnakeCase(enumName) + "_";
	for (const value of values) {
		if (!value.name.toLowerCase().startsWith(prefix)) return;
		const shortName = value.name.substring(prefix.length);
		if (shortName.length == 0) return;
		if (/^\d/.test(shortName)) return;
	}
	return prefix;
}
/**
* Finds the custom JSON name of an enum value, set with the option
* `(pb.enumvalue.json).string` from google/protobuf/json_enumvalue_options.proto.
*
* Extensions are stored as unknown fields, so we read the option from the
* wire format instead of importing the extension, which depends on this file.
*/
function findEnumValueJsonName(proto) {
	var _a, _b;
	const extensionNumber = 998;
	const fieldNumber = 1;
	let jsonName;
	for (const uf of (_b = (_a = proto.options) === null || _a === void 0 ? void 0 : _a.$unknown) !== null && _b !== void 0 ? _b : []) {
		if (uf.no !== extensionNumber || uf.wireType !== WireType.LengthDelimited) continue;
		const reader = new BinaryReader(new BinaryReader(uf.data).bytes());
		while (reader.pos < reader.len) {
			const [no, wireType] = reader.tag();
			if (no === fieldNumber && wireType === WireType.LengthDelimited) jsonName = reader.string();
			else reader.skip(wireType, no);
		}
	}
	return jsonName;
}
/**
* Converts lowerCamelCase or UpperCamelCase into lower_snake_case.
* This is used to find shared prefixes in an enum.
*/
function camelToSnakeCase(camel) {
	return (camel.substring(0, 1) + camel.substring(1).replace(/[A-Z]/g, (c) => "_" + c)).toLowerCase();
}
/**
* Create a fully qualified name for a protobuf type or extension field.
*
* The fully qualified name for messages, enumerations, and services is
* constructed by concatenating the package name (if present), parent
* message names (for nested types), and the type name. We omit the leading
* dot added by protobuf compilers. Examples:
* - mypackage.MyMessage
* - mypackage.MyMessage.NestedMessage
*
* The fully qualified name for extension fields is constructed by
* concatenating the package name (if present), parent message names (for
* extensions declared within a message), and the field name. Examples:
* - mypackage.extfield
* - mypackage.MyMessage.extfield
*/
function makeTypeName(proto, parent, file) {
	let typeName;
	if (parent) typeName = `${parent.typeName}.${proto.name}`;
	else if (file.proto.package.length > 0) typeName = `${file.proto.package}.${proto.name}`;
	else typeName = `${proto.name}`;
	return typeName;
}
/**
* Remove the leading dot from a fully qualified type name.
*/
function trimLeadingDot(typeName) {
	return typeName.startsWith(".") ? typeName.substring(1) : typeName;
}
/**
* Did the user put the field in a oneof group?
* Synthetic oneofs for proto3 optionals are ignored.
*/
function findOneof(proto, allOneofs) {
	if (!unsafeIsSetExplicit(proto, "oneofIndex")) return;
	if (proto.proto3Optional) return;
	const oneof = allOneofs[proto.oneofIndex];
	assert(oneof, `invalid FieldDescriptorProto: oneof #${proto.oneofIndex} for field #${proto.number} not found`);
	return oneof;
}
/**
* Presence of the field.
* See https://protobuf.dev/programming-guides/field_presence/
*/
function getFieldPresence(proto, oneof, isExtension, parent) {
	if (proto.label == LABEL_REQUIRED) return LEGACY_REQUIRED$2;
	if (proto.label == LABEL_REPEATED) return IMPLICIT$3;
	if (!!oneof || proto.proto3Optional) return EXPLICIT;
	if (isExtension) return EXPLICIT;
	const resolved = resolveFeature("fieldPresence", {
		proto,
		parent
	});
	if (resolved == IMPLICIT$3 && (proto.type == TYPE_MESSAGE || proto.type == TYPE_GROUP)) return EXPLICIT;
	return resolved;
}
/**
* Pack this repeated field?
*/
function isPackedField(proto, parent) {
	if (proto.label != LABEL_REPEATED) return false;
	switch (proto.type) {
		case TYPE_STRING:
		case TYPE_BYTES:
		case TYPE_GROUP:
		case TYPE_MESSAGE: return false;
	}
	const o = proto.options;
	if (o && unsafeIsSetExplicit(o, "packed")) return o.packed;
	return PACKED == resolveFeature("repeatedFieldEncoding", {
		proto,
		parent
	});
}
/**
* Find the key and value fields of a synthetic map entry message.
*/
function findMapEntryFields(mapEntry) {
	const key = mapEntry.fields.find((f) => f.number === 1);
	const value = mapEntry.fields.find((f) => f.number === 2);
	assert(key && key.fieldKind == "scalar" && key.scalar != ScalarType.BYTES && key.scalar != ScalarType.FLOAT && key.scalar != ScalarType.DOUBLE && value && value.fieldKind != "list" && value.fieldKind != "map");
	return {
		key,
		value
	};
}
/**
* Enumerations can be open or closed.
* See https://protobuf.dev/programming-guides/enum/
*/
function isEnumOpen(desc) {
	var _a;
	return OPEN == resolveFeature("enumType", {
		proto: desc.proto,
		parent: (_a = desc.parent) !== null && _a !== void 0 ? _a : desc.file
	});
}
/**
* Encode the message delimited (a.k.a. proto2 group encoding), or
* length-prefixed?
*/
function isDelimitedEncoding(proto, parent) {
	if (proto.type == TYPE_GROUP) return true;
	return DELIMITED == resolveFeature("messageEncoding", {
		proto,
		parent
	});
}
/**
* Reject invalid UTF-8 when reading string fields from the binary wire format?
* Driven by the resolved `utf8_validation` feature: VERIFY (proto3 / editions
* 2023+ default) enforces; NONE (proto2 default) does not.
*/
function isUtf8Validated(proto, parent) {
	return VERIFY == resolveFeature("utf8Validation", {
		proto,
		parent
	});
}
function resolveFeature(name, ref) {
	var _a, _b;
	const featureSet = (_a = ref.proto.options) === null || _a === void 0 ? void 0 : _a.features;
	if (featureSet) {
		const val = featureSet[name];
		if (val != 0) return val;
	}
	if ("kind" in ref) {
		if (ref.kind == "message") return resolveFeature(name, (_b = ref.parent) !== null && _b !== void 0 ? _b : ref.file);
		const editionDefaults = featureDefaults[ref.edition];
		if (!editionDefaults) throw new Error(`feature default for edition ${ref.edition} not found`);
		return editionDefaults[name];
	}
	return resolveFeature(name, ref.parent);
}
/**
* Assert that condition is truthy or throw error (with message)
*/
function assert(condition, msg) {
	if (!condition) throw new Error(msg);
}
// node_modules/@bufbuild/protobuf/dist/esm/codegenv2/boot.js
/**
* Hydrate a file descriptor for google/protobuf/descriptor.proto from a plain
* object.
*
* See createFileDescriptorProtoBoot() for details.
*
* @private
*/
function boot(boot) {
	const root = bootFileDescriptorProto(boot);
	root.messageType.forEach(restoreJsonNames);
	return createFileRegistry(root, () => void 0).getFile(root.name);
}
/**
* Creates the message google.protobuf.FileDescriptorProto from an object literal.
*
* See createFileDescriptorProtoBoot() for details.
*
* @private
*/
function bootFileDescriptorProto(init) {
	return Object.assign(Object.create({
		syntax: "",
		edition: 0
	}), Object.assign(Object.assign({
		$typeName: "google.protobuf.FileDescriptorProto",
		dependency: [],
		publicDependency: [],
		weakDependency: [],
		optionDependency: [],
		service: [],
		extension: []
	}, init), {
		messageType: init.messageType.map(bootDescriptorProto),
		enumType: init.enumType.map(bootEnumDescriptorProto)
	}));
}
function bootDescriptorProto(init) {
	var _a, _b, _c, _d, _e, _f, _g, _h;
	return Object.assign(Object.create({ visibility: 0 }), {
		$typeName: "google.protobuf.DescriptorProto",
		name: init.name,
		field: (_b = (_a = init.field) === null || _a === void 0 ? void 0 : _a.map(bootFieldDescriptorProto)) !== null && _b !== void 0 ? _b : [],
		extension: [],
		nestedType: (_d = (_c = init.nestedType) === null || _c === void 0 ? void 0 : _c.map(bootDescriptorProto)) !== null && _d !== void 0 ? _d : [],
		enumType: (_f = (_e = init.enumType) === null || _e === void 0 ? void 0 : _e.map(bootEnumDescriptorProto)) !== null && _f !== void 0 ? _f : [],
		extensionRange: (_h = (_g = init.extensionRange) === null || _g === void 0 ? void 0 : _g.map((e) => Object.assign({ $typeName: "google.protobuf.DescriptorProto.ExtensionRange" }, e))) !== null && _h !== void 0 ? _h : [],
		oneofDecl: [],
		reservedRange: [],
		reservedName: []
	});
}
function bootFieldDescriptorProto(init) {
	return Object.assign(Object.create({
		label: 1,
		typeName: "",
		extendee: "",
		defaultValue: "",
		oneofIndex: 0,
		jsonName: "",
		proto3Optional: false
	}), Object.assign(Object.assign({ $typeName: "google.protobuf.FieldDescriptorProto" }, init), { options: init.options ? bootFieldOptions(init.options) : void 0 }));
}
function bootFieldOptions(init) {
	var _a, _b, _c;
	return Object.assign(Object.create({
		ctype: 0,
		packed: false,
		jstype: 0,
		lazy: false,
		unverifiedLazy: false,
		deprecated: false,
		weak: false,
		debugRedact: false,
		retention: 0
	}), Object.assign(Object.assign({ $typeName: "google.protobuf.FieldOptions" }, init), {
		targets: (_a = init.targets) !== null && _a !== void 0 ? _a : [],
		editionDefaults: (_c = (_b = init.editionDefaults) === null || _b === void 0 ? void 0 : _b.map((e) => Object.assign({ $typeName: "google.protobuf.FieldOptions.EditionDefault" }, e))) !== null && _c !== void 0 ? _c : [],
		uninterpretedOption: []
	}));
}
function bootEnumDescriptorProto(init) {
	return Object.assign(Object.create({ visibility: 0 }), {
		$typeName: "google.protobuf.EnumDescriptorProto",
		name: init.name,
		reservedName: [],
		reservedRange: [],
		value: init.value.map((e) => Object.assign({ $typeName: "google.protobuf.EnumValueDescriptorProto" }, e))
	});
}
// node_modules/@bufbuild/protobuf/dist/esm/codegenv2/message.js
/**
* Hydrate a message descriptor.
*
* @private
*/
function messageDesc(file, path, ...paths) {
	return paths.reduce((acc, cur) => acc.nestedMessages[cur], file.messages[path]);
}
/**
* Describes the message google.protobuf.FileDescriptorProto.
* Use `create(FileDescriptorProtoSchema)` to create a new message.
*/
var FileDescriptorProtoSchema = /*@__PURE__*/ messageDesc(/* @__PURE__ */ boot({
	"name": "google/protobuf/descriptor.proto",
	"package": "google.protobuf",
	"messageType": [
		{
			"name": "FileDescriptorSet",
			"field": [{
				"name": "file",
				"number": 1,
				"type": 11,
				"label": 3,
				"typeName": ".google.protobuf.FileDescriptorProto"
			}],
			"extensionRange": [{
				"start": 536e6,
				"end": 536000001
			}]
		},
		{
			"name": "FileDescriptorProto",
			"field": [
				{
					"name": "name",
					"number": 1,
					"type": 9,
					"label": 1
				},
				{
					"name": "package",
					"number": 2,
					"type": 9,
					"label": 1
				},
				{
					"name": "dependency",
					"number": 3,
					"type": 9,
					"label": 3
				},
				{
					"name": "public_dependency",
					"number": 10,
					"type": 5,
					"label": 3
				},
				{
					"name": "weak_dependency",
					"number": 11,
					"type": 5,
					"label": 3
				},
				{
					"name": "option_dependency",
					"number": 15,
					"type": 9,
					"label": 3
				},
				{
					"name": "message_type",
					"number": 4,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.DescriptorProto"
				},
				{
					"name": "enum_type",
					"number": 5,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.EnumDescriptorProto"
				},
				{
					"name": "service",
					"number": 6,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.ServiceDescriptorProto"
				},
				{
					"name": "extension",
					"number": 7,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.FieldDescriptorProto"
				},
				{
					"name": "options",
					"number": 8,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FileOptions"
				},
				{
					"name": "source_code_info",
					"number": 9,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.SourceCodeInfo"
				},
				{
					"name": "syntax",
					"number": 12,
					"type": 9,
					"label": 1
				},
				{
					"name": "edition",
					"number": 14,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.Edition"
				}
			]
		},
		{
			"name": "DescriptorProto",
			"field": [
				{
					"name": "name",
					"number": 1,
					"type": 9,
					"label": 1
				},
				{
					"name": "field",
					"number": 2,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.FieldDescriptorProto"
				},
				{
					"name": "extension",
					"number": 6,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.FieldDescriptorProto"
				},
				{
					"name": "nested_type",
					"number": 3,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.DescriptorProto"
				},
				{
					"name": "enum_type",
					"number": 4,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.EnumDescriptorProto"
				},
				{
					"name": "extension_range",
					"number": 5,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.DescriptorProto.ExtensionRange"
				},
				{
					"name": "oneof_decl",
					"number": 8,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.OneofDescriptorProto"
				},
				{
					"name": "options",
					"number": 7,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.MessageOptions"
				},
				{
					"name": "reserved_range",
					"number": 9,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.DescriptorProto.ReservedRange"
				},
				{
					"name": "reserved_name",
					"number": 10,
					"type": 9,
					"label": 3
				},
				{
					"name": "visibility",
					"number": 11,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.SymbolVisibility"
				}
			],
			"nestedType": [{
				"name": "ExtensionRange",
				"field": [
					{
						"name": "start",
						"number": 1,
						"type": 5,
						"label": 1
					},
					{
						"name": "end",
						"number": 2,
						"type": 5,
						"label": 1
					},
					{
						"name": "options",
						"number": 3,
						"type": 11,
						"label": 1,
						"typeName": ".google.protobuf.ExtensionRangeOptions"
					}
				]
			}, {
				"name": "ReservedRange",
				"field": [{
					"name": "start",
					"number": 1,
					"type": 5,
					"label": 1
				}, {
					"name": "end",
					"number": 2,
					"type": 5,
					"label": 1
				}]
			}]
		},
		{
			"name": "ExtensionRangeOptions",
			"field": [
				{
					"name": "uninterpreted_option",
					"number": 999,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption"
				},
				{
					"name": "declaration",
					"number": 2,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.ExtensionRangeOptions.Declaration",
					"options": { "retention": 2 }
				},
				{
					"name": "features",
					"number": 50,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet"
				},
				{
					"name": "verification",
					"number": 3,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.ExtensionRangeOptions.VerificationState",
					"defaultValue": "UNVERIFIED",
					"options": { "retention": 2 }
				}
			],
			"nestedType": [{
				"name": "Declaration",
				"field": [
					{
						"name": "number",
						"number": 1,
						"type": 5,
						"label": 1
					},
					{
						"name": "full_name",
						"number": 2,
						"type": 9,
						"label": 1
					},
					{
						"name": "type",
						"number": 3,
						"type": 9,
						"label": 1
					},
					{
						"name": "reserved",
						"number": 5,
						"type": 8,
						"label": 1
					},
					{
						"name": "repeated",
						"number": 6,
						"type": 8,
						"label": 1
					}
				]
			}],
			"enumType": [{
				"name": "VerificationState",
				"value": [{
					"name": "DECLARATION",
					"number": 0
				}, {
					"name": "UNVERIFIED",
					"number": 1
				}]
			}],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "FieldDescriptorProto",
			"field": [
				{
					"name": "name",
					"number": 1,
					"type": 9,
					"label": 1
				},
				{
					"name": "number",
					"number": 3,
					"type": 5,
					"label": 1
				},
				{
					"name": "label",
					"number": 4,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FieldDescriptorProto.Label"
				},
				{
					"name": "type",
					"number": 5,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FieldDescriptorProto.Type"
				},
				{
					"name": "type_name",
					"number": 6,
					"type": 9,
					"label": 1
				},
				{
					"name": "extendee",
					"number": 2,
					"type": 9,
					"label": 1
				},
				{
					"name": "default_value",
					"number": 7,
					"type": 9,
					"label": 1
				},
				{
					"name": "oneof_index",
					"number": 9,
					"type": 5,
					"label": 1
				},
				{
					"name": "json_name",
					"number": 10,
					"type": 9,
					"label": 1
				},
				{
					"name": "options",
					"number": 8,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FieldOptions"
				},
				{
					"name": "proto3_optional",
					"number": 17,
					"type": 8,
					"label": 1
				}
			],
			"enumType": [{
				"name": "Type",
				"value": [
					{
						"name": "TYPE_DOUBLE",
						"number": 1
					},
					{
						"name": "TYPE_FLOAT",
						"number": 2
					},
					{
						"name": "TYPE_INT64",
						"number": 3
					},
					{
						"name": "TYPE_UINT64",
						"number": 4
					},
					{
						"name": "TYPE_INT32",
						"number": 5
					},
					{
						"name": "TYPE_FIXED64",
						"number": 6
					},
					{
						"name": "TYPE_FIXED32",
						"number": 7
					},
					{
						"name": "TYPE_BOOL",
						"number": 8
					},
					{
						"name": "TYPE_STRING",
						"number": 9
					},
					{
						"name": "TYPE_GROUP",
						"number": 10
					},
					{
						"name": "TYPE_MESSAGE",
						"number": 11
					},
					{
						"name": "TYPE_BYTES",
						"number": 12
					},
					{
						"name": "TYPE_UINT32",
						"number": 13
					},
					{
						"name": "TYPE_ENUM",
						"number": 14
					},
					{
						"name": "TYPE_SFIXED32",
						"number": 15
					},
					{
						"name": "TYPE_SFIXED64",
						"number": 16
					},
					{
						"name": "TYPE_SINT32",
						"number": 17
					},
					{
						"name": "TYPE_SINT64",
						"number": 18
					}
				]
			}, {
				"name": "Label",
				"value": [
					{
						"name": "LABEL_OPTIONAL",
						"number": 1
					},
					{
						"name": "LABEL_REPEATED",
						"number": 3
					},
					{
						"name": "LABEL_REQUIRED",
						"number": 2
					}
				]
			}]
		},
		{
			"name": "OneofDescriptorProto",
			"field": [{
				"name": "name",
				"number": 1,
				"type": 9,
				"label": 1
			}, {
				"name": "options",
				"number": 2,
				"type": 11,
				"label": 1,
				"typeName": ".google.protobuf.OneofOptions"
			}]
		},
		{
			"name": "EnumDescriptorProto",
			"field": [
				{
					"name": "name",
					"number": 1,
					"type": 9,
					"label": 1
				},
				{
					"name": "value",
					"number": 2,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.EnumValueDescriptorProto"
				},
				{
					"name": "options",
					"number": 3,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.EnumOptions"
				},
				{
					"name": "reserved_range",
					"number": 4,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.EnumDescriptorProto.EnumReservedRange"
				},
				{
					"name": "reserved_name",
					"number": 5,
					"type": 9,
					"label": 3
				},
				{
					"name": "visibility",
					"number": 6,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.SymbolVisibility"
				}
			],
			"nestedType": [{
				"name": "EnumReservedRange",
				"field": [{
					"name": "start",
					"number": 1,
					"type": 5,
					"label": 1
				}, {
					"name": "end",
					"number": 2,
					"type": 5,
					"label": 1
				}]
			}]
		},
		{
			"name": "EnumValueDescriptorProto",
			"field": [
				{
					"name": "name",
					"number": 1,
					"type": 9,
					"label": 1
				},
				{
					"name": "number",
					"number": 2,
					"type": 5,
					"label": 1
				},
				{
					"name": "options",
					"number": 3,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.EnumValueOptions"
				}
			]
		},
		{
			"name": "ServiceDescriptorProto",
			"field": [
				{
					"name": "name",
					"number": 1,
					"type": 9,
					"label": 1
				},
				{
					"name": "method",
					"number": 2,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.MethodDescriptorProto"
				},
				{
					"name": "options",
					"number": 3,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.ServiceOptions"
				}
			]
		},
		{
			"name": "MethodDescriptorProto",
			"field": [
				{
					"name": "name",
					"number": 1,
					"type": 9,
					"label": 1
				},
				{
					"name": "input_type",
					"number": 2,
					"type": 9,
					"label": 1
				},
				{
					"name": "output_type",
					"number": 3,
					"type": 9,
					"label": 1
				},
				{
					"name": "options",
					"number": 4,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.MethodOptions"
				},
				{
					"name": "client_streaming",
					"number": 5,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "server_streaming",
					"number": 6,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				}
			]
		},
		{
			"name": "FileOptions",
			"field": [
				{
					"name": "java_package",
					"number": 1,
					"type": 9,
					"label": 1
				},
				{
					"name": "java_outer_classname",
					"number": 8,
					"type": 9,
					"label": 1
				},
				{
					"name": "java_multiple_files",
					"number": 10,
					"type": 8,
					"label": 1,
					"defaultValue": "false",
					"options": {}
				},
				{
					"name": "java_generate_equals_and_hash",
					"number": 20,
					"type": 8,
					"label": 1,
					"options": { "deprecated": true }
				},
				{
					"name": "java_string_check_utf8",
					"number": 27,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "optimize_for",
					"number": 9,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FileOptions.OptimizeMode",
					"defaultValue": "SPEED"
				},
				{
					"name": "go_package",
					"number": 11,
					"type": 9,
					"label": 1
				},
				{
					"name": "cc_generic_services",
					"number": 16,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "java_generic_services",
					"number": 17,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "py_generic_services",
					"number": 18,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "deprecated",
					"number": 23,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "cc_enable_arenas",
					"number": 31,
					"type": 8,
					"label": 1,
					"defaultValue": "true",
					"options": {}
				},
				{
					"name": "objc_class_prefix",
					"number": 36,
					"type": 9,
					"label": 1
				},
				{
					"name": "csharp_namespace",
					"number": 37,
					"type": 9,
					"label": 1
				},
				{
					"name": "swift_prefix",
					"number": 39,
					"type": 9,
					"label": 1
				},
				{
					"name": "php_class_prefix",
					"number": 40,
					"type": 9,
					"label": 1
				},
				{
					"name": "php_namespace",
					"number": 41,
					"type": 9,
					"label": 1
				},
				{
					"name": "php_metadata_namespace",
					"number": 44,
					"type": 9,
					"label": 1
				},
				{
					"name": "ruby_package",
					"number": 45,
					"type": 9,
					"label": 1
				},
				{
					"name": "features",
					"number": 50,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet"
				},
				{
					"name": "uninterpreted_option",
					"number": 999,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption"
				}
			],
			"enumType": [{
				"name": "OptimizeMode",
				"value": [
					{
						"name": "SPEED",
						"number": 1
					},
					{
						"name": "CODE_SIZE",
						"number": 2
					},
					{
						"name": "LITE_RUNTIME",
						"number": 3
					}
				]
			}],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "MessageOptions",
			"field": [
				{
					"name": "message_set_wire_format",
					"number": 1,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "no_standard_descriptor_accessor",
					"number": 2,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "deprecated",
					"number": 3,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "map_entry",
					"number": 7,
					"type": 8,
					"label": 1
				},
				{
					"name": "deprecated_legacy_json_field_conflicts",
					"number": 11,
					"type": 8,
					"label": 1,
					"options": { "deprecated": true }
				},
				{
					"name": "features",
					"number": 12,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet"
				},
				{
					"name": "uninterpreted_option",
					"number": 999,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption"
				}
			],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "FieldOptions",
			"field": [
				{
					"name": "ctype",
					"number": 1,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FieldOptions.CType",
					"defaultValue": "STRING"
				},
				{
					"name": "packed",
					"number": 2,
					"type": 8,
					"label": 1
				},
				{
					"name": "jstype",
					"number": 6,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FieldOptions.JSType",
					"defaultValue": "JS_NORMAL"
				},
				{
					"name": "lazy",
					"number": 5,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "unverified_lazy",
					"number": 15,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "deprecated",
					"number": 3,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "weak",
					"number": 10,
					"type": 8,
					"label": 1,
					"defaultValue": "false",
					"options": { "deprecated": true }
				},
				{
					"name": "debug_redact",
					"number": 16,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "retention",
					"number": 17,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FieldOptions.OptionRetention"
				},
				{
					"name": "targets",
					"number": 19,
					"type": 14,
					"label": 3,
					"typeName": ".google.protobuf.FieldOptions.OptionTargetType"
				},
				{
					"name": "edition_defaults",
					"number": 20,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.FieldOptions.EditionDefault"
				},
				{
					"name": "features",
					"number": 21,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet"
				},
				{
					"name": "feature_support",
					"number": 22,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FieldOptions.FeatureSupport"
				},
				{
					"name": "uninterpreted_option",
					"number": 999,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption"
				}
			],
			"nestedType": [{
				"name": "EditionDefault",
				"field": [{
					"name": "edition",
					"number": 3,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.Edition"
				}, {
					"name": "value",
					"number": 2,
					"type": 9,
					"label": 1
				}]
			}, {
				"name": "FeatureSupport",
				"field": [
					{
						"name": "edition_introduced",
						"number": 1,
						"type": 14,
						"label": 1,
						"typeName": ".google.protobuf.Edition"
					},
					{
						"name": "edition_deprecated",
						"number": 2,
						"type": 14,
						"label": 1,
						"typeName": ".google.protobuf.Edition"
					},
					{
						"name": "deprecation_warning",
						"number": 3,
						"type": 9,
						"label": 1
					},
					{
						"name": "edition_removed",
						"number": 4,
						"type": 14,
						"label": 1,
						"typeName": ".google.protobuf.Edition"
					},
					{
						"name": "removal_error",
						"number": 5,
						"type": 9,
						"label": 1
					}
				]
			}],
			"enumType": [
				{
					"name": "CType",
					"value": [
						{
							"name": "STRING",
							"number": 0
						},
						{
							"name": "CORD",
							"number": 1
						},
						{
							"name": "STRING_PIECE",
							"number": 2
						}
					]
				},
				{
					"name": "JSType",
					"value": [
						{
							"name": "JS_NORMAL",
							"number": 0
						},
						{
							"name": "JS_STRING",
							"number": 1
						},
						{
							"name": "JS_NUMBER",
							"number": 2
						}
					]
				},
				{
					"name": "OptionRetention",
					"value": [
						{
							"name": "RETENTION_UNKNOWN",
							"number": 0
						},
						{
							"name": "RETENTION_RUNTIME",
							"number": 1
						},
						{
							"name": "RETENTION_SOURCE",
							"number": 2
						}
					]
				},
				{
					"name": "OptionTargetType",
					"value": [
						{
							"name": "TARGET_TYPE_UNKNOWN",
							"number": 0
						},
						{
							"name": "TARGET_TYPE_FILE",
							"number": 1
						},
						{
							"name": "TARGET_TYPE_EXTENSION_RANGE",
							"number": 2
						},
						{
							"name": "TARGET_TYPE_MESSAGE",
							"number": 3
						},
						{
							"name": "TARGET_TYPE_FIELD",
							"number": 4
						},
						{
							"name": "TARGET_TYPE_ONEOF",
							"number": 5
						},
						{
							"name": "TARGET_TYPE_ENUM",
							"number": 6
						},
						{
							"name": "TARGET_TYPE_ENUM_ENTRY",
							"number": 7
						},
						{
							"name": "TARGET_TYPE_SERVICE",
							"number": 8
						},
						{
							"name": "TARGET_TYPE_METHOD",
							"number": 9
						}
					]
				}
			],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "OneofOptions",
			"field": [{
				"name": "features",
				"number": 1,
				"type": 11,
				"label": 1,
				"typeName": ".google.protobuf.FeatureSet"
			}, {
				"name": "uninterpreted_option",
				"number": 999,
				"type": 11,
				"label": 3,
				"typeName": ".google.protobuf.UninterpretedOption"
			}],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "EnumOptions",
			"field": [
				{
					"name": "allow_alias",
					"number": 2,
					"type": 8,
					"label": 1
				},
				{
					"name": "deprecated",
					"number": 3,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "deprecated_legacy_json_field_conflicts",
					"number": 6,
					"type": 8,
					"label": 1,
					"options": { "deprecated": true }
				},
				{
					"name": "features",
					"number": 7,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet"
				},
				{
					"name": "uninterpreted_option",
					"number": 999,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption"
				}
			],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "EnumValueOptions",
			"field": [
				{
					"name": "deprecated",
					"number": 1,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "features",
					"number": 2,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet"
				},
				{
					"name": "debug_redact",
					"number": 3,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "feature_support",
					"number": 4,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FieldOptions.FeatureSupport"
				},
				{
					"name": "uninterpreted_option",
					"number": 999,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption"
				}
			],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "ServiceOptions",
			"field": [
				{
					"name": "features",
					"number": 34,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet"
				},
				{
					"name": "deprecated",
					"number": 33,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "uninterpreted_option",
					"number": 999,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption"
				}
			],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "MethodOptions",
			"field": [
				{
					"name": "deprecated",
					"number": 33,
					"type": 8,
					"label": 1,
					"defaultValue": "false"
				},
				{
					"name": "idempotency_level",
					"number": 34,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.MethodOptions.IdempotencyLevel",
					"defaultValue": "IDEMPOTENCY_UNKNOWN"
				},
				{
					"name": "features",
					"number": 35,
					"type": 11,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet"
				},
				{
					"name": "uninterpreted_option",
					"number": 999,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption"
				}
			],
			"enumType": [{
				"name": "IdempotencyLevel",
				"value": [
					{
						"name": "IDEMPOTENCY_UNKNOWN",
						"number": 0
					},
					{
						"name": "NO_SIDE_EFFECTS",
						"number": 1
					},
					{
						"name": "IDEMPOTENT",
						"number": 2
					}
				]
			}],
			"extensionRange": [{
				"start": 990,
				"end": 999
			}, {
				"start": 1e3,
				"end": 536870912
			}]
		},
		{
			"name": "UninterpretedOption",
			"field": [
				{
					"name": "name",
					"number": 2,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.UninterpretedOption.NamePart"
				},
				{
					"name": "identifier_value",
					"number": 3,
					"type": 9,
					"label": 1
				},
				{
					"name": "positive_int_value",
					"number": 4,
					"type": 4,
					"label": 1
				},
				{
					"name": "negative_int_value",
					"number": 5,
					"type": 3,
					"label": 1
				},
				{
					"name": "double_value",
					"number": 6,
					"type": 1,
					"label": 1
				},
				{
					"name": "string_value",
					"number": 7,
					"type": 12,
					"label": 1
				},
				{
					"name": "aggregate_value",
					"number": 8,
					"type": 9,
					"label": 1
				}
			],
			"nestedType": [{
				"name": "NamePart",
				"field": [{
					"name": "name_part",
					"number": 1,
					"type": 9,
					"label": 2
				}, {
					"name": "is_extension",
					"number": 2,
					"type": 8,
					"label": 2
				}]
			}]
		},
		{
			"name": "FeatureSet",
			"field": [
				{
					"name": "field_presence",
					"number": 1,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.FieldPresence",
					"options": {
						"retention": 1,
						"targets": [4, 1],
						"editionDefaults": [
							{
								"value": "EXPLICIT",
								"edition": 900
							},
							{
								"value": "IMPLICIT",
								"edition": 999
							},
							{
								"value": "EXPLICIT",
								"edition": 1e3
							}
						]
					}
				},
				{
					"name": "enum_type",
					"number": 2,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.EnumType",
					"options": {
						"retention": 1,
						"targets": [6, 1],
						"editionDefaults": [{
							"value": "CLOSED",
							"edition": 900
						}, {
							"value": "OPEN",
							"edition": 999
						}]
					}
				},
				{
					"name": "repeated_field_encoding",
					"number": 3,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.RepeatedFieldEncoding",
					"options": {
						"retention": 1,
						"targets": [4, 1],
						"editionDefaults": [{
							"value": "EXPANDED",
							"edition": 900
						}, {
							"value": "PACKED",
							"edition": 999
						}]
					}
				},
				{
					"name": "utf8_validation",
					"number": 4,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.Utf8Validation",
					"options": {
						"retention": 1,
						"targets": [4, 1],
						"editionDefaults": [{
							"value": "NONE",
							"edition": 900
						}, {
							"value": "VERIFY",
							"edition": 999
						}]
					}
				},
				{
					"name": "message_encoding",
					"number": 5,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.MessageEncoding",
					"options": {
						"retention": 1,
						"targets": [4, 1],
						"editionDefaults": [{
							"value": "LENGTH_PREFIXED",
							"edition": 900
						}]
					}
				},
				{
					"name": "json_format",
					"number": 6,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.JsonFormat",
					"options": {
						"retention": 1,
						"targets": [
							3,
							6,
							1
						],
						"editionDefaults": [{
							"value": "LEGACY_BEST_EFFORT",
							"edition": 900
						}, {
							"value": "ALLOW",
							"edition": 999
						}]
					}
				},
				{
					"name": "enforce_naming_style",
					"number": 7,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.EnforceNamingStyle",
					"options": {
						"retention": 2,
						"targets": [
							1,
							2,
							3,
							4,
							5,
							6,
							7,
							8,
							9
						],
						"editionDefaults": [
							{
								"value": "STYLE_LEGACY",
								"edition": 900
							},
							{
								"value": "STYLE2024",
								"edition": 1001
							},
							{
								"value": "STYLE2026",
								"edition": 1002
							}
						]
					}
				},
				{
					"name": "default_symbol_visibility",
					"number": 8,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.VisibilityFeature.DefaultSymbolVisibility",
					"options": {
						"retention": 2,
						"targets": [1],
						"editionDefaults": [
							{
								"value": "EXPORT_ALL",
								"edition": 900
							},
							{
								"value": "EXPORT_TOP_LEVEL",
								"edition": 1001
							},
							{
								"value": "STRICT",
								"edition": 1002
							}
						]
					}
				},
				{
					"name": "enforce_proto_limits",
					"number": 9,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.FeatureSet.ProtoLimitsFeature.EnforceProtoLimits",
					"options": {
						"retention": 2,
						"targets": [
							6,
							3,
							4,
							5
						],
						"editionDefaults": [{
							"value": "LEGACY_NO_EXPLICIT_LIMITS",
							"edition": 900
						}, {
							"value": "PROTO_LIMITS2026",
							"edition": 1002
						}]
					}
				}
			],
			"nestedType": [{
				"name": "VisibilityFeature",
				"enumType": [{
					"name": "DefaultSymbolVisibility",
					"value": [
						{
							"name": "DEFAULT_SYMBOL_VISIBILITY_UNKNOWN",
							"number": 0
						},
						{
							"name": "EXPORT_ALL",
							"number": 1
						},
						{
							"name": "EXPORT_TOP_LEVEL",
							"number": 2
						},
						{
							"name": "LOCAL_ALL",
							"number": 3
						},
						{
							"name": "STRICT",
							"number": 4
						}
					]
				}]
			}, {
				"name": "ProtoLimitsFeature",
				"enumType": [{
					"name": "EnforceProtoLimits",
					"value": [
						{
							"name": "PROTO_LIMITS_UNKNOWN",
							"number": 0
						},
						{
							"name": "LEGACY_NO_EXPLICIT_LIMITS",
							"number": 1
						},
						{
							"name": "PROTO_LIMITS2026",
							"number": 2
						}
					]
				}]
			}],
			"enumType": [
				{
					"name": "FieldPresence",
					"value": [
						{
							"name": "FIELD_PRESENCE_UNKNOWN",
							"number": 0
						},
						{
							"name": "EXPLICIT",
							"number": 1
						},
						{
							"name": "IMPLICIT",
							"number": 2
						},
						{
							"name": "LEGACY_REQUIRED",
							"number": 3
						}
					]
				},
				{
					"name": "EnumType",
					"value": [
						{
							"name": "ENUM_TYPE_UNKNOWN",
							"number": 0
						},
						{
							"name": "OPEN",
							"number": 1
						},
						{
							"name": "CLOSED",
							"number": 2
						}
					]
				},
				{
					"name": "RepeatedFieldEncoding",
					"value": [
						{
							"name": "REPEATED_FIELD_ENCODING_UNKNOWN",
							"number": 0
						},
						{
							"name": "PACKED",
							"number": 1
						},
						{
							"name": "EXPANDED",
							"number": 2
						}
					]
				},
				{
					"name": "Utf8Validation",
					"value": [
						{
							"name": "UTF8_VALIDATION_UNKNOWN",
							"number": 0
						},
						{
							"name": "VERIFY",
							"number": 2
						},
						{
							"name": "NONE",
							"number": 3
						}
					]
				},
				{
					"name": "MessageEncoding",
					"value": [
						{
							"name": "MESSAGE_ENCODING_UNKNOWN",
							"number": 0
						},
						{
							"name": "LENGTH_PREFIXED",
							"number": 1
						},
						{
							"name": "DELIMITED",
							"number": 2
						}
					]
				},
				{
					"name": "JsonFormat",
					"value": [
						{
							"name": "JSON_FORMAT_UNKNOWN",
							"number": 0
						},
						{
							"name": "ALLOW",
							"number": 1
						},
						{
							"name": "LEGACY_BEST_EFFORT",
							"number": 2
						}
					]
				},
				{
					"name": "EnforceNamingStyle",
					"value": [
						{
							"name": "ENFORCE_NAMING_STYLE_UNKNOWN",
							"number": 0
						},
						{
							"name": "STYLE2024",
							"number": 1
						},
						{
							"name": "STYLE_LEGACY",
							"number": 2
						},
						{
							"name": "STYLE2026",
							"number": 3
						}
					]
				}
			],
			"extensionRange": [
				{
					"start": 1e3,
					"end": 9995
				},
				{
					"start": 9995,
					"end": 1e4
				},
				{
					"start": 1e4,
					"end": 10001
				}
			]
		},
		{
			"name": "FeatureSetDefaults",
			"field": [
				{
					"name": "defaults",
					"number": 1,
					"type": 11,
					"label": 3,
					"typeName": ".google.protobuf.FeatureSetDefaults.FeatureSetEditionDefault"
				},
				{
					"name": "minimum_edition",
					"number": 4,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.Edition"
				},
				{
					"name": "maximum_edition",
					"number": 5,
					"type": 14,
					"label": 1,
					"typeName": ".google.protobuf.Edition"
				}
			],
			"nestedType": [{
				"name": "FeatureSetEditionDefault",
				"field": [
					{
						"name": "edition",
						"number": 3,
						"type": 14,
						"label": 1,
						"typeName": ".google.protobuf.Edition"
					},
					{
						"name": "overridable_features",
						"number": 4,
						"type": 11,
						"label": 1,
						"typeName": ".google.protobuf.FeatureSet"
					},
					{
						"name": "fixed_features",
						"number": 5,
						"type": 11,
						"label": 1,
						"typeName": ".google.protobuf.FeatureSet"
					}
				]
			}]
		},
		{
			"name": "SourceCodeInfo",
			"field": [{
				"name": "location",
				"number": 1,
				"type": 11,
				"label": 3,
				"typeName": ".google.protobuf.SourceCodeInfo.Location"
			}],
			"nestedType": [{
				"name": "Location",
				"field": [
					{
						"name": "path",
						"number": 1,
						"type": 5,
						"label": 3,
						"options": { "packed": true }
					},
					{
						"name": "span",
						"number": 2,
						"type": 5,
						"label": 3,
						"options": { "packed": true }
					},
					{
						"name": "leading_comments",
						"number": 3,
						"type": 9,
						"label": 1
					},
					{
						"name": "trailing_comments",
						"number": 4,
						"type": 9,
						"label": 1
					},
					{
						"name": "leading_detached_comments",
						"number": 6,
						"type": 9,
						"label": 3
					}
				]
			}],
			"extensionRange": [{
				"start": 536e6,
				"end": 536000001
			}]
		},
		{
			"name": "GeneratedCodeInfo",
			"field": [{
				"name": "annotation",
				"number": 1,
				"type": 11,
				"label": 3,
				"typeName": ".google.protobuf.GeneratedCodeInfo.Annotation"
			}],
			"nestedType": [{
				"name": "Annotation",
				"field": [
					{
						"name": "path",
						"number": 1,
						"type": 5,
						"label": 3,
						"options": { "packed": true }
					},
					{
						"name": "source_file",
						"number": 2,
						"type": 9,
						"label": 1
					},
					{
						"name": "begin",
						"number": 3,
						"type": 5,
						"label": 1
					},
					{
						"name": "end",
						"number": 4,
						"type": 5,
						"label": 1
					},
					{
						"name": "semantic",
						"number": 5,
						"type": 14,
						"label": 1,
						"typeName": ".google.protobuf.GeneratedCodeInfo.Annotation.Semantic"
					}
				],
				"enumType": [{
					"name": "Semantic",
					"value": [
						{
							"name": "NONE",
							"number": 0
						},
						{
							"name": "SET",
							"number": 1
						},
						{
							"name": "ALIAS",
							"number": 2
						}
					]
				}]
			}]
		}
	],
	"enumType": [{
		"name": "Edition",
		"value": [
			{
				"name": "EDITION_UNKNOWN",
				"number": 0
			},
			{
				"name": "EDITION_LEGACY",
				"number": 900
			},
			{
				"name": "EDITION_PROTO2",
				"number": 998
			},
			{
				"name": "EDITION_PROTO3",
				"number": 999
			},
			{
				"name": "EDITION_2023",
				"number": 1e3
			},
			{
				"name": "EDITION_2024",
				"number": 1001
			},
			{
				"name": "EDITION_2026",
				"number": 1002
			},
			{
				"name": "EDITION_UNSTABLE",
				"number": 9999
			},
			{
				"name": "EDITION_1_TEST_ONLY",
				"number": 1
			},
			{
				"name": "EDITION_2_TEST_ONLY",
				"number": 2
			},
			{
				"name": "EDITION_99997_TEST_ONLY",
				"number": 99997
			},
			{
				"name": "EDITION_99998_TEST_ONLY",
				"number": 99998
			},
			{
				"name": "EDITION_99999_TEST_ONLY",
				"number": 99999
			},
			{
				"name": "EDITION_MAX",
				"number": 2147483647
			}
		]
	}, {
		"name": "SymbolVisibility",
		"value": [
			{
				"name": "VISIBILITY_UNSET",
				"number": 0
			},
			{
				"name": "VISIBILITY_LOCAL",
				"number": 1
			},
			{
				"name": "VISIBILITY_EXPORT",
				"number": 2
			}
		]
	}]
}), 1);
/**
* The verification state of the extension range.
*
* @generated from enum google.protobuf.ExtensionRangeOptions.VerificationState
*/
var ExtensionRangeOptions_VerificationState;
(function(ExtensionRangeOptions_VerificationState) {
	/**
	* All the extensions of the range must be declared.
	*
	* @generated from enum value: DECLARATION = 0;
	*/
	ExtensionRangeOptions_VerificationState[ExtensionRangeOptions_VerificationState["DECLARATION"] = 0] = "DECLARATION";
	/**
	* @generated from enum value: UNVERIFIED = 1;
	*/
	ExtensionRangeOptions_VerificationState[ExtensionRangeOptions_VerificationState["UNVERIFIED"] = 1] = "UNVERIFIED";
})(ExtensionRangeOptions_VerificationState || (ExtensionRangeOptions_VerificationState = {}));
/**
* @generated from enum google.protobuf.FieldDescriptorProto.Type
*/
var FieldDescriptorProto_Type;
(function(FieldDescriptorProto_Type) {
	/**
	* 0 is reserved for errors.
	* Order is weird for historical reasons.
	*
	* @generated from enum value: TYPE_DOUBLE = 1;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["DOUBLE"] = 1] = "DOUBLE";
	/**
	* @generated from enum value: TYPE_FLOAT = 2;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["FLOAT"] = 2] = "FLOAT";
	/**
	* Not ZigZag encoded.  Negative numbers take 10 bytes.  Use TYPE_SINT64 if
	* negative values are likely.
	*
	* @generated from enum value: TYPE_INT64 = 3;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["INT64"] = 3] = "INT64";
	/**
	* @generated from enum value: TYPE_UINT64 = 4;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["UINT64"] = 4] = "UINT64";
	/**
	* Not ZigZag encoded.  Negative numbers take 10 bytes.  Use TYPE_SINT32 if
	* negative values are likely.
	*
	* @generated from enum value: TYPE_INT32 = 5;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["INT32"] = 5] = "INT32";
	/**
	* @generated from enum value: TYPE_FIXED64 = 6;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["FIXED64"] = 6] = "FIXED64";
	/**
	* @generated from enum value: TYPE_FIXED32 = 7;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["FIXED32"] = 7] = "FIXED32";
	/**
	* @generated from enum value: TYPE_BOOL = 8;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["BOOL"] = 8] = "BOOL";
	/**
	* @generated from enum value: TYPE_STRING = 9;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["STRING"] = 9] = "STRING";
	/**
	* Tag-delimited aggregate.
	* Group type is deprecated and not supported after google.protobuf. However, Proto3
	* implementations should still be able to parse the group wire format and
	* treat group fields as unknown fields.  In Editions, the group wire format
	* can be enabled via the `message_encoding` feature.
	*
	* @generated from enum value: TYPE_GROUP = 10;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["GROUP"] = 10] = "GROUP";
	/**
	* Length-delimited aggregate.
	*
	* @generated from enum value: TYPE_MESSAGE = 11;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["MESSAGE"] = 11] = "MESSAGE";
	/**
	* New in version 2.
	*
	* @generated from enum value: TYPE_BYTES = 12;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["BYTES"] = 12] = "BYTES";
	/**
	* @generated from enum value: TYPE_UINT32 = 13;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["UINT32"] = 13] = "UINT32";
	/**
	* @generated from enum value: TYPE_ENUM = 14;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["ENUM"] = 14] = "ENUM";
	/**
	* @generated from enum value: TYPE_SFIXED32 = 15;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["SFIXED32"] = 15] = "SFIXED32";
	/**
	* @generated from enum value: TYPE_SFIXED64 = 16;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["SFIXED64"] = 16] = "SFIXED64";
	/**
	* Uses ZigZag encoding.
	*
	* @generated from enum value: TYPE_SINT32 = 17;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["SINT32"] = 17] = "SINT32";
	/**
	* Uses ZigZag encoding.
	*
	* @generated from enum value: TYPE_SINT64 = 18;
	*/
	FieldDescriptorProto_Type[FieldDescriptorProto_Type["SINT64"] = 18] = "SINT64";
})(FieldDescriptorProto_Type || (FieldDescriptorProto_Type = {}));
/**
* @generated from enum google.protobuf.FieldDescriptorProto.Label
*/
var FieldDescriptorProto_Label;
(function(FieldDescriptorProto_Label) {
	/**
	* 0 is reserved for errors
	*
	* @generated from enum value: LABEL_OPTIONAL = 1;
	*/
	FieldDescriptorProto_Label[FieldDescriptorProto_Label["OPTIONAL"] = 1] = "OPTIONAL";
	/**
	* @generated from enum value: LABEL_REPEATED = 3;
	*/
	FieldDescriptorProto_Label[FieldDescriptorProto_Label["REPEATED"] = 3] = "REPEATED";
	/**
	* The required label is only allowed in google.protobuf.  In proto3 and Editions
	* it's explicitly prohibited.  In Editions, the `field_presence` feature
	* can be used to get this behavior.
	*
	* @generated from enum value: LABEL_REQUIRED = 2;
	*/
	FieldDescriptorProto_Label[FieldDescriptorProto_Label["REQUIRED"] = 2] = "REQUIRED";
})(FieldDescriptorProto_Label || (FieldDescriptorProto_Label = {}));
/**
* Generated classes can be optimized for speed or code size.
*
* @generated from enum google.protobuf.FileOptions.OptimizeMode
*/
var FileOptions_OptimizeMode;
(function(FileOptions_OptimizeMode) {
	/**
	* Generate complete code for parsing, serialization,
	*
	* @generated from enum value: SPEED = 1;
	*/
	FileOptions_OptimizeMode[FileOptions_OptimizeMode["SPEED"] = 1] = "SPEED";
	/**
	* etc.
	*
	* Use ReflectionOps to implement these methods.
	*
	* @generated from enum value: CODE_SIZE = 2;
	*/
	FileOptions_OptimizeMode[FileOptions_OptimizeMode["CODE_SIZE"] = 2] = "CODE_SIZE";
	/**
	* Generate code using MessageLite and the lite runtime.
	*
	* @generated from enum value: LITE_RUNTIME = 3;
	*/
	FileOptions_OptimizeMode[FileOptions_OptimizeMode["LITE_RUNTIME"] = 3] = "LITE_RUNTIME";
})(FileOptions_OptimizeMode || (FileOptions_OptimizeMode = {}));
/**
* @generated from enum google.protobuf.FieldOptions.CType
*/
var FieldOptions_CType;
(function(FieldOptions_CType) {
	/**
	* Default mode.
	*
	* @generated from enum value: STRING = 0;
	*/
	FieldOptions_CType[FieldOptions_CType["STRING"] = 0] = "STRING";
	/**
	* The option [ctype=CORD] may be applied to a non-repeated field of type
	* "bytes". It indicates that in C++, the data should be stored in a Cord
	* instead of a string.  For very large strings, this may reduce memory
	* fragmentation. It may also allow better performance when parsing from a
	* Cord, or when parsing with aliasing enabled, as the parsed Cord may then
	* alias the original buffer.
	*
	* @generated from enum value: CORD = 1;
	*/
	FieldOptions_CType[FieldOptions_CType["CORD"] = 1] = "CORD";
	/**
	* @generated from enum value: STRING_PIECE = 2;
	*/
	FieldOptions_CType[FieldOptions_CType["STRING_PIECE"] = 2] = "STRING_PIECE";
})(FieldOptions_CType || (FieldOptions_CType = {}));
/**
* @generated from enum google.protobuf.FieldOptions.JSType
*/
var FieldOptions_JSType;
(function(FieldOptions_JSType) {
	/**
	* Use the default type.
	*
	* @generated from enum value: JS_NORMAL = 0;
	*/
	FieldOptions_JSType[FieldOptions_JSType["JS_NORMAL"] = 0] = "JS_NORMAL";
	/**
	* Use JavaScript strings.
	*
	* @generated from enum value: JS_STRING = 1;
	*/
	FieldOptions_JSType[FieldOptions_JSType["JS_STRING"] = 1] = "JS_STRING";
	/**
	* Use JavaScript numbers.
	*
	* @generated from enum value: JS_NUMBER = 2;
	*/
	FieldOptions_JSType[FieldOptions_JSType["JS_NUMBER"] = 2] = "JS_NUMBER";
})(FieldOptions_JSType || (FieldOptions_JSType = {}));
/**
* If set to RETENTION_SOURCE, the option will be omitted from the binary.
*
* @generated from enum google.protobuf.FieldOptions.OptionRetention
*/
var FieldOptions_OptionRetention;
(function(FieldOptions_OptionRetention) {
	/**
	* @generated from enum value: RETENTION_UNKNOWN = 0;
	*/
	FieldOptions_OptionRetention[FieldOptions_OptionRetention["RETENTION_UNKNOWN"] = 0] = "RETENTION_UNKNOWN";
	/**
	* @generated from enum value: RETENTION_RUNTIME = 1;
	*/
	FieldOptions_OptionRetention[FieldOptions_OptionRetention["RETENTION_RUNTIME"] = 1] = "RETENTION_RUNTIME";
	/**
	* @generated from enum value: RETENTION_SOURCE = 2;
	*/
	FieldOptions_OptionRetention[FieldOptions_OptionRetention["RETENTION_SOURCE"] = 2] = "RETENTION_SOURCE";
})(FieldOptions_OptionRetention || (FieldOptions_OptionRetention = {}));
/**
* This indicates the types of entities that the field may apply to when used
* as an option. If it is unset, then the field may be freely used as an
* option on any kind of entity.
*
* @generated from enum google.protobuf.FieldOptions.OptionTargetType
*/
var FieldOptions_OptionTargetType;
(function(FieldOptions_OptionTargetType) {
	/**
	* @generated from enum value: TARGET_TYPE_UNKNOWN = 0;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_UNKNOWN"] = 0] = "TARGET_TYPE_UNKNOWN";
	/**
	* @generated from enum value: TARGET_TYPE_FILE = 1;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_FILE"] = 1] = "TARGET_TYPE_FILE";
	/**
	* @generated from enum value: TARGET_TYPE_EXTENSION_RANGE = 2;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_EXTENSION_RANGE"] = 2] = "TARGET_TYPE_EXTENSION_RANGE";
	/**
	* @generated from enum value: TARGET_TYPE_MESSAGE = 3;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_MESSAGE"] = 3] = "TARGET_TYPE_MESSAGE";
	/**
	* @generated from enum value: TARGET_TYPE_FIELD = 4;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_FIELD"] = 4] = "TARGET_TYPE_FIELD";
	/**
	* @generated from enum value: TARGET_TYPE_ONEOF = 5;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_ONEOF"] = 5] = "TARGET_TYPE_ONEOF";
	/**
	* @generated from enum value: TARGET_TYPE_ENUM = 6;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_ENUM"] = 6] = "TARGET_TYPE_ENUM";
	/**
	* @generated from enum value: TARGET_TYPE_ENUM_ENTRY = 7;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_ENUM_ENTRY"] = 7] = "TARGET_TYPE_ENUM_ENTRY";
	/**
	* @generated from enum value: TARGET_TYPE_SERVICE = 8;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_SERVICE"] = 8] = "TARGET_TYPE_SERVICE";
	/**
	* @generated from enum value: TARGET_TYPE_METHOD = 9;
	*/
	FieldOptions_OptionTargetType[FieldOptions_OptionTargetType["TARGET_TYPE_METHOD"] = 9] = "TARGET_TYPE_METHOD";
})(FieldOptions_OptionTargetType || (FieldOptions_OptionTargetType = {}));
/**
* Is this method side-effect-free (or safe in HTTP parlance), or idempotent,
* or neither? HTTP based RPC implementation may choose GET verb for safe
* methods, and PUT verb for idempotent methods instead of the default POST.
*
* @generated from enum google.protobuf.MethodOptions.IdempotencyLevel
*/
var MethodOptions_IdempotencyLevel;
(function(MethodOptions_IdempotencyLevel) {
	/**
	* @generated from enum value: IDEMPOTENCY_UNKNOWN = 0;
	*/
	MethodOptions_IdempotencyLevel[MethodOptions_IdempotencyLevel["IDEMPOTENCY_UNKNOWN"] = 0] = "IDEMPOTENCY_UNKNOWN";
	/**
	* implies idempotent
	*
	* @generated from enum value: NO_SIDE_EFFECTS = 1;
	*/
	MethodOptions_IdempotencyLevel[MethodOptions_IdempotencyLevel["NO_SIDE_EFFECTS"] = 1] = "NO_SIDE_EFFECTS";
	/**
	* idempotent, but may have side effects
	*
	* @generated from enum value: IDEMPOTENT = 2;
	*/
	MethodOptions_IdempotencyLevel[MethodOptions_IdempotencyLevel["IDEMPOTENT"] = 2] = "IDEMPOTENT";
})(MethodOptions_IdempotencyLevel || (MethodOptions_IdempotencyLevel = {}));
/**
* @generated from enum google.protobuf.FeatureSet.VisibilityFeature.DefaultSymbolVisibility
*/
var FeatureSet_VisibilityFeature_DefaultSymbolVisibility;
(function(FeatureSet_VisibilityFeature_DefaultSymbolVisibility) {
	/**
	* @generated from enum value: DEFAULT_SYMBOL_VISIBILITY_UNKNOWN = 0;
	*/
	FeatureSet_VisibilityFeature_DefaultSymbolVisibility[FeatureSet_VisibilityFeature_DefaultSymbolVisibility["DEFAULT_SYMBOL_VISIBILITY_UNKNOWN"] = 0] = "DEFAULT_SYMBOL_VISIBILITY_UNKNOWN";
	/**
	* Default pre-EDITION_2024, all UNSET visibility are export.
	*
	* @generated from enum value: EXPORT_ALL = 1;
	*/
	FeatureSet_VisibilityFeature_DefaultSymbolVisibility[FeatureSet_VisibilityFeature_DefaultSymbolVisibility["EXPORT_ALL"] = 1] = "EXPORT_ALL";
	/**
	* All top-level symbols default to export, nested default to local.
	*
	* @generated from enum value: EXPORT_TOP_LEVEL = 2;
	*/
	FeatureSet_VisibilityFeature_DefaultSymbolVisibility[FeatureSet_VisibilityFeature_DefaultSymbolVisibility["EXPORT_TOP_LEVEL"] = 2] = "EXPORT_TOP_LEVEL";
	/**
	* All symbols default to local.
	*
	* @generated from enum value: LOCAL_ALL = 3;
	*/
	FeatureSet_VisibilityFeature_DefaultSymbolVisibility[FeatureSet_VisibilityFeature_DefaultSymbolVisibility["LOCAL_ALL"] = 3] = "LOCAL_ALL";
	/**
	* All symbols local by default. Nested types cannot be exported.
	* With special case caveat for message { enum {} reserved 1 to max; }
	* This is the recommended setting for new protos.
	*
	* @generated from enum value: STRICT = 4;
	*/
	FeatureSet_VisibilityFeature_DefaultSymbolVisibility[FeatureSet_VisibilityFeature_DefaultSymbolVisibility["STRICT"] = 4] = "STRICT";
})(FeatureSet_VisibilityFeature_DefaultSymbolVisibility || (FeatureSet_VisibilityFeature_DefaultSymbolVisibility = {}));
/**
* @generated from enum google.protobuf.FeatureSet.ProtoLimitsFeature.EnforceProtoLimits
*/
var FeatureSet_ProtoLimitsFeature_EnforceProtoLimits;
(function(FeatureSet_ProtoLimitsFeature_EnforceProtoLimits) {
	/**
	* @generated from enum value: PROTO_LIMITS_UNKNOWN = 0;
	*/
	FeatureSet_ProtoLimitsFeature_EnforceProtoLimits[FeatureSet_ProtoLimitsFeature_EnforceProtoLimits["PROTO_LIMITS_UNKNOWN"] = 0] = "PROTO_LIMITS_UNKNOWN";
	/**
	* Default pre-EDITION_2026: there are no limit enforcement at the protoc
	* level. Practical limits still exist, but they will tend to fail while
	* compiling protoc-generated code, and these limits tend to be language
	* or toolchain specific.
	*
	* @generated from enum value: LEGACY_NO_EXPLICIT_LIMITS = 1;
	*/
	FeatureSet_ProtoLimitsFeature_EnforceProtoLimits[FeatureSet_ProtoLimitsFeature_EnforceProtoLimits["LEGACY_NO_EXPLICIT_LIMITS"] = 1] = "LEGACY_NO_EXPLICIT_LIMITS";
	/**
	* A set of limits enforced by Edition 2026 by default. For a detailed
	* list of all the limits please consult the Edition 2026 documentation.
	*
	* @generated from enum value: PROTO_LIMITS2026 = 2;
	*/
	FeatureSet_ProtoLimitsFeature_EnforceProtoLimits[FeatureSet_ProtoLimitsFeature_EnforceProtoLimits["PROTO_LIMITS2026"] = 2] = "PROTO_LIMITS2026";
})(FeatureSet_ProtoLimitsFeature_EnforceProtoLimits || (FeatureSet_ProtoLimitsFeature_EnforceProtoLimits = {}));
/**
* @generated from enum google.protobuf.FeatureSet.FieldPresence
*/
var FeatureSet_FieldPresence;
(function(FeatureSet_FieldPresence) {
	/**
	* @generated from enum value: FIELD_PRESENCE_UNKNOWN = 0;
	*/
	FeatureSet_FieldPresence[FeatureSet_FieldPresence["FIELD_PRESENCE_UNKNOWN"] = 0] = "FIELD_PRESENCE_UNKNOWN";
	/**
	* @generated from enum value: EXPLICIT = 1;
	*/
	FeatureSet_FieldPresence[FeatureSet_FieldPresence["EXPLICIT"] = 1] = "EXPLICIT";
	/**
	* @generated from enum value: IMPLICIT = 2;
	*/
	FeatureSet_FieldPresence[FeatureSet_FieldPresence["IMPLICIT"] = 2] = "IMPLICIT";
	/**
	* @generated from enum value: LEGACY_REQUIRED = 3;
	*/
	FeatureSet_FieldPresence[FeatureSet_FieldPresence["LEGACY_REQUIRED"] = 3] = "LEGACY_REQUIRED";
})(FeatureSet_FieldPresence || (FeatureSet_FieldPresence = {}));
/**
* @generated from enum google.protobuf.FeatureSet.EnumType
*/
var FeatureSet_EnumType;
(function(FeatureSet_EnumType) {
	/**
	* @generated from enum value: ENUM_TYPE_UNKNOWN = 0;
	*/
	FeatureSet_EnumType[FeatureSet_EnumType["ENUM_TYPE_UNKNOWN"] = 0] = "ENUM_TYPE_UNKNOWN";
	/**
	* @generated from enum value: OPEN = 1;
	*/
	FeatureSet_EnumType[FeatureSet_EnumType["OPEN"] = 1] = "OPEN";
	/**
	* @generated from enum value: CLOSED = 2;
	*/
	FeatureSet_EnumType[FeatureSet_EnumType["CLOSED"] = 2] = "CLOSED";
})(FeatureSet_EnumType || (FeatureSet_EnumType = {}));
/**
* @generated from enum google.protobuf.FeatureSet.RepeatedFieldEncoding
*/
var FeatureSet_RepeatedFieldEncoding;
(function(FeatureSet_RepeatedFieldEncoding) {
	/**
	* @generated from enum value: REPEATED_FIELD_ENCODING_UNKNOWN = 0;
	*/
	FeatureSet_RepeatedFieldEncoding[FeatureSet_RepeatedFieldEncoding["REPEATED_FIELD_ENCODING_UNKNOWN"] = 0] = "REPEATED_FIELD_ENCODING_UNKNOWN";
	/**
	* @generated from enum value: PACKED = 1;
	*/
	FeatureSet_RepeatedFieldEncoding[FeatureSet_RepeatedFieldEncoding["PACKED"] = 1] = "PACKED";
	/**
	* @generated from enum value: EXPANDED = 2;
	*/
	FeatureSet_RepeatedFieldEncoding[FeatureSet_RepeatedFieldEncoding["EXPANDED"] = 2] = "EXPANDED";
})(FeatureSet_RepeatedFieldEncoding || (FeatureSet_RepeatedFieldEncoding = {}));
/**
* @generated from enum google.protobuf.FeatureSet.Utf8Validation
*/
var FeatureSet_Utf8Validation;
(function(FeatureSet_Utf8Validation) {
	/**
	* @generated from enum value: UTF8_VALIDATION_UNKNOWN = 0;
	*/
	FeatureSet_Utf8Validation[FeatureSet_Utf8Validation["UTF8_VALIDATION_UNKNOWN"] = 0] = "UTF8_VALIDATION_UNKNOWN";
	/**
	* @generated from enum value: VERIFY = 2;
	*/
	FeatureSet_Utf8Validation[FeatureSet_Utf8Validation["VERIFY"] = 2] = "VERIFY";
	/**
	* @generated from enum value: NONE = 3;
	*/
	FeatureSet_Utf8Validation[FeatureSet_Utf8Validation["NONE"] = 3] = "NONE";
})(FeatureSet_Utf8Validation || (FeatureSet_Utf8Validation = {}));
/**
* @generated from enum google.protobuf.FeatureSet.MessageEncoding
*/
var FeatureSet_MessageEncoding;
(function(FeatureSet_MessageEncoding) {
	/**
	* @generated from enum value: MESSAGE_ENCODING_UNKNOWN = 0;
	*/
	FeatureSet_MessageEncoding[FeatureSet_MessageEncoding["MESSAGE_ENCODING_UNKNOWN"] = 0] = "MESSAGE_ENCODING_UNKNOWN";
	/**
	* @generated from enum value: LENGTH_PREFIXED = 1;
	*/
	FeatureSet_MessageEncoding[FeatureSet_MessageEncoding["LENGTH_PREFIXED"] = 1] = "LENGTH_PREFIXED";
	/**
	* @generated from enum value: DELIMITED = 2;
	*/
	FeatureSet_MessageEncoding[FeatureSet_MessageEncoding["DELIMITED"] = 2] = "DELIMITED";
})(FeatureSet_MessageEncoding || (FeatureSet_MessageEncoding = {}));
/**
* @generated from enum google.protobuf.FeatureSet.JsonFormat
*/
var FeatureSet_JsonFormat;
(function(FeatureSet_JsonFormat) {
	/**
	* @generated from enum value: JSON_FORMAT_UNKNOWN = 0;
	*/
	FeatureSet_JsonFormat[FeatureSet_JsonFormat["JSON_FORMAT_UNKNOWN"] = 0] = "JSON_FORMAT_UNKNOWN";
	/**
	* @generated from enum value: ALLOW = 1;
	*/
	FeatureSet_JsonFormat[FeatureSet_JsonFormat["ALLOW"] = 1] = "ALLOW";
	/**
	* @generated from enum value: LEGACY_BEST_EFFORT = 2;
	*/
	FeatureSet_JsonFormat[FeatureSet_JsonFormat["LEGACY_BEST_EFFORT"] = 2] = "LEGACY_BEST_EFFORT";
})(FeatureSet_JsonFormat || (FeatureSet_JsonFormat = {}));
/**
* @generated from enum google.protobuf.FeatureSet.EnforceNamingStyle
*/
var FeatureSet_EnforceNamingStyle;
(function(FeatureSet_EnforceNamingStyle) {
	/**
	* @generated from enum value: ENFORCE_NAMING_STYLE_UNKNOWN = 0;
	*/
	FeatureSet_EnforceNamingStyle[FeatureSet_EnforceNamingStyle["ENFORCE_NAMING_STYLE_UNKNOWN"] = 0] = "ENFORCE_NAMING_STYLE_UNKNOWN";
	/**
	* @generated from enum value: STYLE2024 = 1;
	*/
	FeatureSet_EnforceNamingStyle[FeatureSet_EnforceNamingStyle["STYLE2024"] = 1] = "STYLE2024";
	/**
	* @generated from enum value: STYLE_LEGACY = 2;
	*/
	FeatureSet_EnforceNamingStyle[FeatureSet_EnforceNamingStyle["STYLE_LEGACY"] = 2] = "STYLE_LEGACY";
	/**
	* @generated from enum value: STYLE2026 = 3;
	*/
	FeatureSet_EnforceNamingStyle[FeatureSet_EnforceNamingStyle["STYLE2026"] = 3] = "STYLE2026";
})(FeatureSet_EnforceNamingStyle || (FeatureSet_EnforceNamingStyle = {}));
/**
* Represents the identified object's effect on the element in the original
* .proto file.
*
* @generated from enum google.protobuf.GeneratedCodeInfo.Annotation.Semantic
*/
var GeneratedCodeInfo_Annotation_Semantic;
(function(GeneratedCodeInfo_Annotation_Semantic) {
	/**
	* There is no effect or the effect is indescribable.
	*
	* @generated from enum value: NONE = 0;
	*/
	GeneratedCodeInfo_Annotation_Semantic[GeneratedCodeInfo_Annotation_Semantic["NONE"] = 0] = "NONE";
	/**
	* The element is set or otherwise mutated.
	*
	* @generated from enum value: SET = 1;
	*/
	GeneratedCodeInfo_Annotation_Semantic[GeneratedCodeInfo_Annotation_Semantic["SET"] = 1] = "SET";
	/**
	* An alias to the element is returned.
	*
	* @generated from enum value: ALIAS = 2;
	*/
	GeneratedCodeInfo_Annotation_Semantic[GeneratedCodeInfo_Annotation_Semantic["ALIAS"] = 2] = "ALIAS";
})(GeneratedCodeInfo_Annotation_Semantic || (GeneratedCodeInfo_Annotation_Semantic = {}));
/**
* The full set of known editions.
*
* @generated from enum google.protobuf.Edition
*/
var Edition;
(function(Edition) {
	/**
	* A placeholder for an unknown edition value.
	*
	* @generated from enum value: EDITION_UNKNOWN = 0;
	*/
	Edition[Edition["EDITION_UNKNOWN"] = 0] = "EDITION_UNKNOWN";
	/**
	* A placeholder edition for specifying default behaviors *before* a feature
	* was first introduced.  This is effectively an "infinite past".
	*
	* @generated from enum value: EDITION_LEGACY = 900;
	*/
	Edition[Edition["EDITION_LEGACY"] = 900] = "EDITION_LEGACY";
	/**
	* Legacy syntax "editions".  These pre-date editions, but behave much like
	* distinct editions.  These can't be used to specify the edition of proto
	* files, but feature definitions must supply proto2/proto3 defaults for
	* backwards compatibility.
	*
	* @generated from enum value: EDITION_PROTO2 = 998;
	*/
	Edition[Edition["EDITION_PROTO2"] = 998] = "EDITION_PROTO2";
	/**
	* @generated from enum value: EDITION_PROTO3 = 999;
	*/
	Edition[Edition["EDITION_PROTO3"] = 999] = "EDITION_PROTO3";
	/**
	* Editions that have been released.  The specific values are arbitrary and
	* should not be depended on, but they will always be time-ordered for easy
	* comparison.
	*
	* @generated from enum value: EDITION_2023 = 1000;
	*/
	Edition[Edition["EDITION_2023"] = 1e3] = "EDITION_2023";
	/**
	* @generated from enum value: EDITION_2024 = 1001;
	*/
	Edition[Edition["EDITION_2024"] = 1001] = "EDITION_2024";
	/**
	* @generated from enum value: EDITION_2026 = 1002;
	*/
	Edition[Edition["EDITION_2026"] = 1002] = "EDITION_2026";
	/**
	* A placeholder edition for developing and testing unscheduled features.
	*
	* @generated from enum value: EDITION_UNSTABLE = 9999;
	*/
	Edition[Edition["EDITION_UNSTABLE"] = 9999] = "EDITION_UNSTABLE";
	/**
	* Placeholder editions for testing feature resolution.  These should not be
	* used or relied on outside of tests.
	*
	* @generated from enum value: EDITION_1_TEST_ONLY = 1;
	*/
	Edition[Edition["EDITION_1_TEST_ONLY"] = 1] = "EDITION_1_TEST_ONLY";
	/**
	* @generated from enum value: EDITION_2_TEST_ONLY = 2;
	*/
	Edition[Edition["EDITION_2_TEST_ONLY"] = 2] = "EDITION_2_TEST_ONLY";
	/**
	* @generated from enum value: EDITION_99997_TEST_ONLY = 99997;
	*/
	Edition[Edition["EDITION_99997_TEST_ONLY"] = 99997] = "EDITION_99997_TEST_ONLY";
	/**
	* @generated from enum value: EDITION_99998_TEST_ONLY = 99998;
	*/
	Edition[Edition["EDITION_99998_TEST_ONLY"] = 99998] = "EDITION_99998_TEST_ONLY";
	/**
	* @generated from enum value: EDITION_99999_TEST_ONLY = 99999;
	*/
	Edition[Edition["EDITION_99999_TEST_ONLY"] = 99999] = "EDITION_99999_TEST_ONLY";
	/**
	* Placeholder for specifying unbounded edition support.  This should only
	* ever be used by plugins that can expect to never require any changes to
	* support a new edition.
	*
	* @generated from enum value: EDITION_MAX = 2147483647;
	*/
	Edition[Edition["EDITION_MAX"] = 2147483647] = "EDITION_MAX";
})(Edition || (Edition = {}));
/**
* Describes the 'visibility' of a symbol with respect to the proto import
* system. Symbols can only be imported when the visibility rules do not prevent
* it (ex: local symbols cannot be imported).  Visibility modifiers can only set
* on `message` and `enum` as they are the only types available to be referenced
* from other files.
*
* @generated from enum google.protobuf.SymbolVisibility
*/
var SymbolVisibility;
(function(SymbolVisibility) {
	/**
	* @generated from enum value: VISIBILITY_UNSET = 0;
	*/
	SymbolVisibility[SymbolVisibility["VISIBILITY_UNSET"] = 0] = "VISIBILITY_UNSET";
	/**
	* @generated from enum value: VISIBILITY_LOCAL = 1;
	*/
	SymbolVisibility[SymbolVisibility["VISIBILITY_LOCAL"] = 1] = "VISIBILITY_LOCAL";
	/**
	* @generated from enum value: VISIBILITY_EXPORT = 2;
	*/
	SymbolVisibility[SymbolVisibility["VISIBILITY_EXPORT"] = 2] = "VISIBILITY_EXPORT";
})(SymbolVisibility || (SymbolVisibility = {}));
// node_modules/@bufbuild/protobuf/dist/esm/from-binary.js
/**
* @private Only exported for getExtension()
*/
function makeReadContext$1(options) {
	return Object.assign(Object.assign({
		readUnknownFields: true,
		recursionLimit: 100
	}, options), { depth: 0 });
}
/**
* Parse serialized binary data.
*/
function fromBinary(schema, bytes, options) {
	const message = create(schema);
	compiledReader$1(schema).read(message, new BinaryReader(bytes), makeReadContext$1(options), bytes.byteLength);
	return message;
}
var compiledReaders$1 = /* @__PURE__ */ new WeakMap();
/**
* Return the compiled decoder for a message, compiling it on first use.
*/
function compiledReader$1(desc) {
	let compiled = compiledReaders$1.get(desc);
	if (compiled === void 0) compiled = compileMessage$3(desc);
	return compiled;
}
function compileMessage$3(desc) {
	const descString = String(desc);
	const fieldReaders = /* @__PURE__ */ new Map();
	const compiled = {
		read: compileMessageReader(descString, fieldReaders),
		readGroup: compileGroupReader(descString, fieldReaders)
	};
	compiledReaders$1.set(desc, compiled);
	for (const field of desc.fields) fieldReaders.set(field.number, compileFieldReader$1(field));
	return compiled;
}
/**
* Create a decoder for a length-prefixed message body, dispatching wire
* records to the compiled field decoders by field number.
*/
function compileMessageReader(descString, fieldReaders) {
	return (message, reader, ctx, length) => {
		var _a;
		if (++ctx.depth > ctx.recursionLimit) throw new Error(`cannot decode ${descString} from binary: maximum recursion depth of ${ctx.recursionLimit} reached`);
		const end = reader.pos + length;
		const unknownFields = (_a = message.$unknown) !== null && _a !== void 0 ? _a : [];
		while (reader.pos < end) {
			const [fieldNo, wireType] = reader.tag();
			const fieldReader = fieldReaders.get(fieldNo);
			if (fieldReader === void 0) {
				const data = reader.skip(wireType, fieldNo, ctx.recursionLimit - ctx.depth);
				if (ctx.readUnknownFields) unknownFields.push({
					no: fieldNo,
					wireType,
					data
				});
				continue;
			}
			fieldReader(message, reader, ctx, wireType);
		}
		if (unknownFields.length > 0) message.$unknown = unknownFields;
		ctx.depth--;
	};
}
/**
* Create a decoder for a message with the delimited encoding (group),
* reading until the EndGroup tag, like compileMessageReader.
*/
function compileGroupReader(descString, fieldReaders) {
	return (message, reader, ctx, fieldNo) => {
		var _a;
		if (++ctx.depth > ctx.recursionLimit) throw new Error(`cannot decode ${descString} from binary: maximum recursion depth of ${ctx.recursionLimit} reached`);
		let recordFieldNo;
		let wireType;
		const unknownFields = (_a = message.$unknown) !== null && _a !== void 0 ? _a : [];
		while (reader.pos < reader.len) {
			[recordFieldNo, wireType] = reader.tag();
			if (wireType == WireType.EndGroup) break;
			const fieldReader = fieldReaders.get(recordFieldNo);
			if (fieldReader === void 0) {
				const data = reader.skip(wireType, recordFieldNo, ctx.recursionLimit - ctx.depth);
				if (ctx.readUnknownFields) unknownFields.push({
					no: recordFieldNo,
					wireType,
					data
				});
				continue;
			}
			fieldReader(message, reader, ctx, wireType);
		}
		if (wireType != WireType.EndGroup || recordFieldNo !== fieldNo) throw new Error("invalid end group tag");
		if (unknownFields.length > 0) message.$unknown = unknownFields;
		ctx.depth--;
	};
}
/**
* @private Only exported for getExtension()
*/
function readField(message, reader, field, wireType, ctx) {
	compileFieldReader$1(field)(message[unsafeLocal], reader, ctx, wireType);
}
function compileFieldReader$1(field) {
	switch (field.fieldKind) {
		case "scalar": return compileScalarFieldReader$1(field);
		case "enum": return compileEnumFieldReader$1(field);
		case "message": return compileMessageFieldReader$1(field);
		case "list": return compileListFieldReader$1(field);
		case "map": return compileMapFieldReader$1(field);
	}
}
function compileScalarFieldReader$1(field) {
	const readScalar = compileScalarReader(field.scalar, field.utf8Validation, field.longAsString);
	const localName = field.localName;
	if (field.oneof) {
		const oneofLocalName = field.oneof.localName;
		return (message, reader) => {
			message[oneofLocalName] = {
				case: localName,
				value: readScalar(reader)
			};
		};
	}
	return (message, reader) => {
		message[localName] = readScalar(reader);
	};
}
function compileEnumFieldReader$1(field) {
	var _a;
	const localName = field.localName;
	const oneofLocalName = (_a = field.oneof) === null || _a === void 0 ? void 0 : _a.localName;
	if (field.enum.open) {
		if (oneofLocalName !== void 0) return (message, reader) => {
			message[oneofLocalName] = {
				case: localName,
				value: reader.int32()
			};
		};
		return (message, reader) => {
			message[localName] = reader.int32();
		};
	}
	const values = field.enum.values;
	const fieldNo = field.number;
	return (message, reader, ctx, wireType) => {
		var _a;
		const val = reader.int32();
		if (values.some((v) => v.number === val)) {
			if (oneofLocalName !== void 0) message[oneofLocalName] = {
				case: localName,
				value: val
			};
			else message[localName] = val;
		} else if (ctx.readUnknownFields) {
			const bytes = [];
			varint32write(val, bytes);
			const unknownFields = (_a = message.$unknown) !== null && _a !== void 0 ? _a : [];
			unknownFields.push({
				no: fieldNo,
				wireType,
				data: new Uint8Array(bytes)
			});
			message.$unknown = unknownFields;
		}
	};
}
function compileMessageFieldReader$1(field) {
	const localName = field.localName;
	const { toMessage, toLocal } = localMessageMapper(field);
	const readChild = compileChildReader(field);
	if (field.oneof) {
		const oneofLocalName = field.oneof.localName;
		return (message, reader, ctx) => {
			const oneof = message[oneofLocalName];
			const child = toMessage(oneof.case === localName ? oneof.value : void 0);
			readChild(child, reader, ctx);
			message[oneofLocalName] = {
				case: localName,
				value: toLocal(child)
			};
		};
	}
	return (message, reader, ctx) => {
		const child = toMessage(message[localName]);
		readChild(child, reader, ctx);
		message[localName] = toLocal(child);
	};
}
/**
* Compile a decoder for the wire format of a message field, honoring the
* delimited encoding of the field.
*/
function compileChildReader(field) {
	const compiledChild = compiledReader$1(field.message);
	if (field.delimitedEncoding) {
		const fieldNo = field.number;
		return (child, reader, ctx) => compiledChild.readGroup(child, reader, ctx, fieldNo);
	}
	return (child, reader, ctx) => compiledChild.read(child, reader, ctx, reader.uint32());
}
function compileListFieldReader$1(field) {
	const localName = field.localName;
	if (field.listKind == "message") {
		const { toMessage, toLocal } = localMessageMapper(field);
		const readChild = compileChildReader(field);
		return (message, reader, ctx) => {
			const child = toMessage(void 0);
			readChild(child, reader, ctx);
			message[localName].push(toLocal(child));
		};
	}
	const scalarType = field.listKind == "enum" ? ScalarType.INT32 : field.scalar;
	const longAsString = field.listKind == "scalar" ? field.longAsString : false;
	const readScalar = compileScalarReader(scalarType, field.utf8Validation, longAsString);
	const packedPossible = scalarType != ScalarType.STRING && scalarType != ScalarType.BYTES;
	return (message, reader, ctx, wireType) => {
		const items = message[localName];
		if (wireType == WireType.LengthDelimited && packedPossible) {
			const end = reader.uint32() + reader.pos;
			while (reader.pos < end) items.push(readScalar(reader));
		} else items.push(readScalar(reader));
	};
}
function compileMapFieldReader$1(field) {
	const localName = field.localName;
	const readKey = compileScalarReader(field.mapKey, field.utf8Validation, false);
	const keyZero = scalarZeroValue(field.mapKey, false);
	let readValue;
	let valueDefault;
	switch (field.mapKind) {
		case "scalar": {
			const scalar = field.scalar;
			const readScalar = compileScalarReader(scalar, field.utf8Validation, false);
			readValue = (reader) => readScalar(reader);
			if (scalar == ScalarType.BYTES) valueDefault = () => /* @__PURE__ */ new Uint8Array(0);
			else {
				const zero = scalarZeroValue(scalar, false);
				valueDefault = () => zero;
			}
			break;
		}
		case "enum": {
			const zero = field.enum.values[0].number;
			readValue = (reader) => reader.int32();
			valueDefault = () => zero;
			break;
		}
		case "message": {
			const { toMessage, toLocal } = localMessageMapper(field);
			const readChild = compiledReader$1(field.message).read;
			readValue = (reader, ctx, existing) => {
				const child = toMessage(existing);
				readChild(child, reader, ctx, reader.uint32());
				return toLocal(child);
			};
			valueDefault = () => toLocal(toMessage(void 0));
			break;
		}
	}
	return (message, reader, ctx) => {
		const record = message[localName];
		let key;
		let val;
		const len = reader.uint32();
		const end = reader.pos + len;
		while (reader.pos < end) {
			const [fieldNo] = reader.tag();
			switch (fieldNo) {
				case 1:
					key = readKey(reader);
					break;
				case 2: val = readValue(reader, ctx, val);
			}
		}
		if (key === void 0) key = keyZero;
		if (val === void 0) val = valueDefault();
		setOwn(record, key, val);
	};
}
/**
* Returns a reader for a scalar value. For 64-bit integers, BinaryReader
* already returns the local representation (bigint or string), so, unlike in
* the reflection layer, no validation is needed here.
*/
function compileScalarReader(type, utf8Validation, longAsString) {
	switch (type) {
		case ScalarType.STRING: return (reader) => reader.string(utf8Validation);
		case ScalarType.BOOL: return (reader) => reader.bool();
		case ScalarType.DOUBLE: return (reader) => reader.double();
		case ScalarType.FLOAT: return (reader) => reader.float();
		case ScalarType.INT32: return (reader) => reader.int32();
		case ScalarType.INT64:
			if (longAsString) return (reader) => String(reader.int64());
			return (reader) => reader.int64();
		case ScalarType.UINT64:
			if (longAsString) return (reader) => String(reader.uint64());
			return (reader) => reader.uint64();
		case ScalarType.FIXED64:
			if (longAsString) return (reader) => String(reader.fixed64());
			return (reader) => reader.fixed64();
		case ScalarType.BYTES: return (reader) => reader.bytes();
		case ScalarType.FIXED32: return (reader) => reader.fixed32();
		case ScalarType.SFIXED32: return (reader) => reader.sfixed32();
		case ScalarType.SFIXED64:
			if (longAsString) return (reader) => String(reader.sfixed64());
			return (reader) => reader.sfixed64();
		case ScalarType.SINT64:
			if (longAsString) return (reader) => String(reader.sint64());
			return (reader) => reader.sint64();
		case ScalarType.UINT32: return (reader) => reader.uint32();
		case ScalarType.SINT32: return (reader) => reader.sint32();
	}
}
// node_modules/@bufbuild/protobuf/dist/esm/codegenv2/file.js
/**
* Hydrate a file descriptor.
*
* @private
*/
function fileDesc(b64, imports) {
	var _a;
	const root = fromBinary(FileDescriptorProtoSchema, base64Decode(b64));
	root.messageType.forEach(restoreJsonNames);
	root.dependency = (_a = imports === null || imports === void 0 ? void 0 : imports.map((f) => f.proto.name)) !== null && _a !== void 0 ? _a : [];
	return createFileRegistry(root, (protoFileName) => imports === null || imports === void 0 ? void 0 : imports.find((f) => f.proto.name === protoFileName)).getFile(root.name);
}
// node_modules/@bufbuild/protobuf/dist/esm/wkt/google/protobuf/any_pb.js
/**
* Describes the file google/protobuf/any.proto.
*/
var file_google_protobuf_any = /*@__PURE__*/ fileDesc("Chlnb29nbGUvcHJvdG9idWYvYW55LnByb3RvEg9nb29nbGUucHJvdG9idWYiJgoDQW55EhAKCHR5cGVfdXJsGAEgASgJEg0KBXZhbHVlGAIgASgMQnYKE2NvbS5nb29nbGUucHJvdG9idWZCCEFueVByb3RvUAFaLGdvb2dsZS5nb2xhbmcub3JnL3Byb3RvYnVmL3R5cGVzL2tub3duL2FueXBiogIDR1BCqgIeR29vZ2xlLlByb3RvYnVmLldlbGxLbm93blR5cGVzYgZwcm90bzM");
/**
* Describes the message google.protobuf.Any.
* Use `create(AnySchema)` to create a new message.
*/
var AnySchema = /*@__PURE__*/ messageDesc(file_google_protobuf_any, 0);
// node_modules/@bufbuild/protobuf/dist/esm/to-binary.js
var IMPLICIT$2 = 2;
var LEGACY_REQUIRED$1 = 3;
var writeDefaults = { writeUnknownFields: true };
function makeWriteOptions$1(options) {
	return options ? Object.assign(Object.assign({}, writeDefaults), options) : writeDefaults;
}
function toBinary(schema, message, options) {
	const writer = new BinaryWriter();
	compiledWriter$1(schema)(writer, makeWriteOptions$1(options), message);
	return writer.finish();
}
var compiledWriters$1 = /* @__PURE__ */ new WeakMap();
/**
* Return the compiled encoder for a message, compiling it on first use.
*/
function compiledWriter$1(desc) {
	let compiled = compiledWriters$1.get(desc);
	if (compiled === void 0) compiled = compileMessage$2(desc);
	return compiled;
}
function compileMessage$2(desc) {
	const typeName = desc.typeName;
	const sortedFields = desc.fields.concat().sort((a, b) => a.number - b.number);
	const foreignField = sortedFields[0];
	const fieldWriters = [];
	const compiled = (writer, opts, message) => {
		if (message.$typeName !== typeName && foreignField !== void 0) throw new FieldError(foreignField, `cannot use ${foreignField} with message ${message.$typeName}`, "ForeignFieldError");
		for (let i = 0; i < fieldWriters.length; i++) fieldWriters[i](writer, opts, message);
		const unknown = message.$unknown;
		if (unknown !== void 0 && opts.writeUnknownFields) for (let i = 0; i < unknown.length; i++) {
			const { no, wireType, data } = unknown[i];
			writer.tag(no, wireType).raw(data);
		}
	};
	compiledWriters$1.set(desc, compiled);
	for (const field of sortedFields) fieldWriters.push(compileField$1(field));
	return compiled;
}
function compileField$1(field) {
	switch (field.fieldKind) {
		case "message":
		case "scalar":
		case "enum": return compileSingularField$1(field);
		case "list": return compileListField(field);
		case "map": return compileMapField(field);
	}
}
/**
* Compile an encoder for a singular field: the presence check, and the
* value encoder.
*/
function compileSingularField$1(field) {
	const writeValue = compileSingularValue$1(field);
	const localName = field.localName;
	if (field.oneof) {
		const oneofLocalName = field.oneof.localName;
		return (writer, opts, message) => {
			const oneof = message[oneofLocalName];
			if (oneof.case === localName) writeValue(writer, opts, oneof.value);
		};
	}
	if (field.presence != IMPLICIT$2) {
		const requiredError = field.presence == LEGACY_REQUIRED$1 ? `cannot encode ${field} to binary: required field not set` : void 0;
		return (writer, opts, message) => {
			const value = message[localName];
			if (value !== void 0 && Object.prototype.hasOwnProperty.call(message, localName)) writeValue(writer, opts, value);
			else if (requiredError !== void 0) throw new Error(requiredError);
		};
	}
	if (field.fieldKind == "enum") {
		const zero = field.enum.values[0].number;
		return (writer, opts, message) => {
			const value = message[localName];
			if (value !== zero) writeValue(writer, opts, value);
		};
	}
	switch (field.scalar) {
		case ScalarType.BOOL: return (writer, opts, message) => {
			const value = message[localName];
			if (value !== false) writeValue(writer, opts, value);
		};
		case ScalarType.STRING: return (writer, opts, message) => {
			const value = message[localName];
			if (value !== "") writeValue(writer, opts, value);
		};
		case ScalarType.BYTES: return (writer, opts, message) => {
			const value = message[localName];
			if (!(value instanceof Uint8Array) || value.byteLength > 0) writeValue(writer, opts, value);
		};
		case ScalarType.DOUBLE:
		case ScalarType.FLOAT: return (writer, opts, message) => {
			const value = message[localName];
			if (!Object.is(value, 0)) writeValue(writer, opts, value);
		};
		default: return (writer, opts, message) => {
			const value = message[localName];
			if (value != 0) writeValue(writer, opts, value);
		};
	}
}
/**
* Compile an encoder for the value of a singular field, including the tag.
*/
function compileSingularValue$1(field) {
	switch (field.fieldKind) {
		case "message": {
			const { toMessage } = localMessageMapper(field);
			const writeChild = compileChildWriter(field);
			return (writer, opts, value) => {
				writeChild(writer, opts, toMessage(value));
			};
		}
		case "scalar":
		case "enum": {
			const scalarType = field.fieldKind == "enum" ? ScalarType.INT32 : field.scalar;
			const fieldNo = field.number;
			const wireType = writeTypeOfScalar(scalarType);
			const writeScalar = compileScalarValue$1(scalarType, field.parent.typeName, field.name);
			return (writer, opts, value) => {
				writer.tag(fieldNo, wireType);
				writeScalar(writer, value);
			};
		}
	}
}
function compileListField(field) {
	const localName = field.localName;
	const fieldNo = field.number;
	switch (field.listKind) {
		case "message": {
			const { toMessage } = localMessageMapper(field);
			const writeChild = compileChildWriter(field);
			return (writer, opts, message) => {
				const items = message[localName];
				for (let i = 0; i < items.length; i++) writeChild(writer, opts, toMessage(items[i]));
			};
		}
		case "scalar":
		case "enum": {
			const scalarType = field.listKind == "enum" ? ScalarType.INT32 : field.scalar;
			const writeScalar = compileScalarValue$1(scalarType, field.parent.typeName, field.name);
			if (field.packed) return (writer, opts, message) => {
				const items = message[localName];
				if (items.length == 0) return;
				writer.tag(fieldNo, WireType.LengthDelimited).fork();
				for (let i = 0; i < items.length; i++) writeScalar(writer, items[i]);
				writer.join();
			};
			const wireType = writeTypeOfScalar(scalarType);
			return (writer, opts, message) => {
				const items = message[localName];
				for (let i = 0; i < items.length; i++) {
					writer.tag(fieldNo, wireType);
					writeScalar(writer, items[i]);
				}
			};
		}
	}
}
function compileMapField(field) {
	const localName = field.localName;
	const fieldNo = field.number;
	const writeKey = compileMapKey(field);
	if (field.mapKind == "message") {
		const { toMessage } = localMessageMapper(field);
		const writeMessage = compiledWriter$1(field.message);
		return (writer, opts, message) => {
			const record = message[localName];
			const keys = Object.keys(record);
			for (let i = 0; i < keys.length; i++) {
				const key = keys[i];
				writer.tag(fieldNo, WireType.LengthDelimited).fork();
				writeKey(writer, key);
				writer.tag(2, WireType.LengthDelimited).fork();
				writeMessage(writer, opts, toMessage(record[key]));
				writer.join();
				writer.join();
			}
		};
	}
	const scalarType = field.mapKind == "enum" ? ScalarType.INT32 : field.scalar;
	const valueWireType = writeTypeOfScalar(scalarType);
	const writeScalar = compileScalarValue$1(scalarType, field.parent.typeName, field.name);
	return (writer, opts, message) => {
		const record = message[localName];
		const keys = Object.keys(record);
		for (let i = 0; i < keys.length; i++) {
			const key = keys[i];
			writer.tag(fieldNo, WireType.LengthDelimited).fork();
			writeKey(writer, key);
			writer.tag(2, valueWireType);
			writeScalar(writer, record[key]);
			writer.join();
		}
	};
}
/**
* Compile an encoder for a map key. Map keys are stored as object keys and
* are always strings locally. Convert them to their scalar type before
* writing, like the reflect API does when iterating map entries.
*/
function compileMapKey(field) {
	const wireType = writeTypeOfScalar(field.mapKey);
	const writeScalar = compileScalarValue$1(field.mapKey, field.parent.typeName, field.name);
	const convertKey = compileMapKeyConverter(field.mapKey);
	return (writer, key) => {
		writer.tag(1, wireType);
		writeScalar(writer, convertKey(key));
	};
}
/**
* Returns a converter from an object key (always a string) to the closest
* possible type for the map key type. Invalid keys are passed through to
* the scalar writer, which raises an error for them.
*/
function compileMapKeyConverter(type) {
	switch (type) {
		case ScalarType.STRING: return (key) => key;
		case ScalarType.BOOL: return (key) => key === "true" ? true : key === "false" ? false : key;
		case ScalarType.UINT64:
		case ScalarType.FIXED64: return (key) => {
			try {
				return protoInt64.uParse(key);
			} catch (_a) {
				return key;
			}
		};
		case ScalarType.INT64:
		case ScalarType.SFIXED64:
		case ScalarType.SINT64: return (key) => {
			try {
				return protoInt64.parse(key);
			} catch (_a) {
				return key;
			}
		};
		default: return (key) => {
			const n = Number.parseInt(key);
			return Number.isFinite(n) ? n : key;
		};
	}
}
/**
* Compile an encoder for a bare scalar value (no tag), wrapping errors from
* the writer with the message and field name.
*/
function compileScalarValue$1(type, messageName, fieldName) {
	const writeScalar = compileScalarWrite(type);
	return (writer, value) => {
		try {
			writeScalar(writer, value);
		} catch (e) {
			if (e instanceof Error) throw new Error(`cannot encode field ${messageName}.${fieldName} to binary: ${e.message}`);
			throw e;
		}
	};
}
function compileScalarWrite(type) {
	switch (type) {
		case ScalarType.STRING: return (writer, value) => writer.string(value);
		case ScalarType.BOOL: return (writer, value) => writer.bool(value);
		case ScalarType.DOUBLE: return (writer, value) => writer.double(value);
		case ScalarType.FLOAT: return (writer, value) => writer.float(value);
		case ScalarType.INT32: return (writer, value) => writer.int32(value);
		case ScalarType.INT64: return (writer, value) => writer.int64(value);
		case ScalarType.UINT64: return (writer, value) => writer.uint64(value);
		case ScalarType.FIXED64: return (writer, value) => writer.fixed64(value);
		case ScalarType.BYTES: return (writer, value) => writer.bytes(value);
		case ScalarType.FIXED32: return (writer, value) => writer.fixed32(value);
		case ScalarType.SFIXED32: return (writer, value) => writer.sfixed32(value);
		case ScalarType.SFIXED64: return (writer, value) => writer.sfixed64(value);
		case ScalarType.SINT64: return (writer, value) => writer.sint64(value);
		case ScalarType.UINT32: return (writer, value) => writer.uint32(value);
		case ScalarType.SINT32: return (writer, value) => writer.sint32(value);
	}
}
/**
* Write a single field to binary format, if it is set. Used to serialize
* extensions: extensions always have explicit presence, so an extension
* value that was just set on the container is always written.
*
* @private
*/
function writeField(writer, opts, msg, field) {
	compileField$1(field)(writer, opts, msg[unsafeLocal]);
}
/**
* Compile an encoder for the wire format of a message field, honoring the
* delimited encoding of the field. The tag is written by the encoder.
*/
function compileChildWriter(field) {
	const fieldNo = field.number;
	const writeMessage = compiledWriter$1(field.message);
	if (field.delimitedEncoding) return (writer, opts, child) => {
		writer.tag(fieldNo, WireType.StartGroup);
		writeMessage(writer, opts, child);
		writer.tag(fieldNo, WireType.EndGroup);
	};
	return (writer, opts, child) => {
		writer.tag(fieldNo, WireType.LengthDelimited).fork();
		writeMessage(writer, opts, child);
		writer.join();
	};
}
function writeTypeOfScalar(type) {
	switch (type) {
		case ScalarType.BYTES:
		case ScalarType.STRING: return WireType.LengthDelimited;
		case ScalarType.DOUBLE:
		case ScalarType.FIXED64:
		case ScalarType.SFIXED64: return WireType.Bit64;
		case ScalarType.FIXED32:
		case ScalarType.SFIXED32:
		case ScalarType.FLOAT: return WireType.Bit32;
		default: return WireType.Varint;
	}
}
// node_modules/@bufbuild/protobuf/dist/esm/wkt/any.js
function anyPack(schema, message, into) {
	let ret = false;
	if (!into) {
		into = create(AnySchema);
		ret = true;
	}
	into.value = toBinary(schema, message);
	into.typeUrl = typeNameToUrl(message.$typeName);
	return ret ? into : void 0;
}
function anyIs(any, descOrTypeName) {
	if (any.typeUrl === "") return false;
	return (typeof descOrTypeName == "string" ? descOrTypeName : descOrTypeName.typeName) === typeUrlToName(any.typeUrl);
}
function anyUnpack(any, registryOrMessageDesc) {
	if (any.typeUrl === "") return;
	const desc = registryOrMessageDesc.kind == "message" ? registryOrMessageDesc : registryOrMessageDesc.getMessage(typeUrlToName(any.typeUrl));
	if (!desc || !anyIs(any, desc)) return;
	return fromBinary(desc, any.value);
}
function typeNameToUrl(name) {
	return `type.googleapis.com/${name}`;
}
function typeUrlToName(url) {
	const slash = url.lastIndexOf("/");
	const name = slash >= 0 ? url.substring(slash + 1) : url;
	if (!name.length) throw new Error(`invalid type url: ${url}`);
	return name;
}
// node_modules/@bufbuild/protobuf/dist/esm/wkt/google/protobuf/struct_pb.js
/**
* Describes the file google/protobuf/struct.proto.
*/
var file_google_protobuf_struct = /*@__PURE__*/ fileDesc("Chxnb29nbGUvcHJvdG9idWYvc3RydWN0LnByb3RvEg9nb29nbGUucHJvdG9idWYihAEKBlN0cnVjdBIzCgZmaWVsZHMYASADKAsyIy5nb29nbGUucHJvdG9idWYuU3RydWN0LkZpZWxkc0VudHJ5GkUKC0ZpZWxkc0VudHJ5EgsKA2tleRgBIAEoCRIlCgV2YWx1ZRgCIAEoCzIWLmdvb2dsZS5wcm90b2J1Zi5WYWx1ZToCOAEi6gEKBVZhbHVlEjAKCm51bGxfdmFsdWUYASABKA4yGi5nb29nbGUucHJvdG9idWYuTnVsbFZhbHVlSAASFgoMbnVtYmVyX3ZhbHVlGAIgASgBSAASFgoMc3RyaW5nX3ZhbHVlGAMgASgJSAASFAoKYm9vbF92YWx1ZRgEIAEoCEgAEi8KDHN0cnVjdF92YWx1ZRgFIAEoCzIXLmdvb2dsZS5wcm90b2J1Zi5TdHJ1Y3RIABIwCgpsaXN0X3ZhbHVlGAYgASgLMhouZ29vZ2xlLnByb3RvYnVmLkxpc3RWYWx1ZUgAQgYKBGtpbmQiMwoJTGlzdFZhbHVlEiYKBnZhbHVlcxgBIAMoCzIWLmdvb2dsZS5wcm90b2J1Zi5WYWx1ZSobCglOdWxsVmFsdWUSDgoKTlVMTF9WQUxVRRAAQn8KE2NvbS5nb29nbGUucHJvdG9idWZCC1N0cnVjdFByb3RvUAFaL2dvb2dsZS5nb2xhbmcub3JnL3Byb3RvYnVmL3R5cGVzL2tub3duL3N0cnVjdHBi+AEBogIDR1BCqgIeR29vZ2xlLlByb3RvYnVmLldlbGxLbm93blR5cGVzYgZwcm90bzM");
/**
* Describes the message google.protobuf.Struct.
* Use `create(StructSchema)` to create a new message.
*/
var StructSchema = /*@__PURE__*/ messageDesc(file_google_protobuf_struct, 0);
/**
* Describes the message google.protobuf.Value.
* Use `create(ValueSchema)` to create a new message.
*/
var ValueSchema = /*@__PURE__*/ messageDesc(file_google_protobuf_struct, 1);
/**
* Describes the message google.protobuf.ListValue.
* Use `create(ListValueSchema)` to create a new message.
*/
var ListValueSchema = /*@__PURE__*/ messageDesc(file_google_protobuf_struct, 2);
/**
* Represents a JSON `null`.
*
* `NullValue` is a sentinel, using an enum with only one value to represent
* the null value for the `Value` type union.
*
* A field of type `NullValue` with any value other than `0` is considered
* invalid. Most ProtoJSON serializers will emit a `Value` with a `null_value`
* set as a JSON `null` regardless of the integer value, and so will round trip
* to a `0` value.
*
* @generated from enum google.protobuf.NullValue
*/
var NullValue;
(function(NullValue) {
	/**
	* Null value.
	*
	* @generated from enum value: NULL_VALUE = 0;
	*/
	NullValue[NullValue["NULL_VALUE"] = 0] = "NULL_VALUE";
})(NullValue || (NullValue = {}));
// node_modules/@bufbuild/protobuf/dist/esm/extensions.js
/**
* Retrieve an extension value from a message.
*
* The function never returns undefined. Use hasExtension() to check whether an
* extension is set. If the extension is not set, this function returns the
* default value (if one was specified in the protobuf source), or the zero value
* (for example `0` for numeric types, `[]` for repeated extension fields, and
* an empty message instance for message fields).
*
* Extensions are stored as unknown fields on a message. To mutate an extension
* value, make sure to store the new value with setExtension() after mutating.
*
* If the extension does not extend the given message, an error is raised.
*/
function getExtension(message, extension, options) {
	assertExtendee(extension, message);
	const ufs = filterUnknownFields(message.$unknown, extension);
	const [container, field, get] = createExtensionContainer(extension);
	const ctx = makeReadContext$1(options);
	for (const uf of ufs) readField(container, new BinaryReader(uf.data), field, uf.wireType, ctx);
	return get();
}
/**
* Set an extension value on a message. If the message already has a value for
* this extension, the value is replaced.
*
* If the extension does not extend the given message, an error is raised.
*/
function setExtension(message, extension, value) {
	var _a;
	assertExtendee(extension, message);
	const ufs = ((_a = message.$unknown) !== null && _a !== void 0 ? _a : []).filter((uf) => uf.no !== extension.number);
	const [container, field] = createExtensionContainer(extension, value);
	const writer = new BinaryWriter();
	writeField(writer, { writeUnknownFields: true }, container, field);
	const reader = new BinaryReader(writer.finish());
	while (reader.pos < reader.len) {
		const [no, wireType] = reader.tag();
		const data = reader.skip(wireType, no);
		ufs.push({
			no,
			wireType,
			data
		});
	}
	message.$unknown = ufs;
}
function filterUnknownFields(unknownFields, extension) {
	if (unknownFields === void 0) return [];
	if (extension.fieldKind === "enum" || extension.fieldKind === "scalar") {
		for (let i = unknownFields.length - 1; i >= 0; --i) if (unknownFields[i].no == extension.number) return [unknownFields[i]];
		return [];
	}
	return unknownFields.filter((uf) => uf.no === extension.number);
}
/**
* @private
*/
function createExtensionContainer(extension, value) {
	const localName = extension.typeName;
	const field = Object.assign(Object.assign({}, extension), {
		kind: "field",
		parent: extension.extendee,
		localName
	});
	const desc = Object.assign(Object.assign({}, extension.extendee), {
		fields: [field],
		members: [field],
		oneofs: []
	});
	const container = create(desc, value !== void 0 ? { [localName]: value } : void 0);
	return [
		reflect(desc, container),
		field,
		() => {
			const value = container[localName];
			if (value === void 0) {
				const desc = extension.message;
				if (isWrapperDesc(desc)) return scalarZeroValue(desc.fields[0].scalar, desc.fields[0].longAsString);
				return create(desc);
			}
			return value;
		}
	];
}
function assertExtendee(extension, message) {
	if (extension.extendee.typeName != message.$typeName) throw new Error(`extension ${extension.typeName} can only be applied to message ${extension.extendee.typeName}`);
}
// node_modules/@bufbuild/protobuf/dist/esm/wkt/json.js
/**
* Minimum google.protobuf.Timestamp in milliseconds (inclusive).
* Only enforced in ProtoJSON.
*
* @private
*/
var timestampMsMin = /*@__PURE__*/ Date.parse("0001-01-01T00:00:00Z");
/**
* Maximum google.protobuf.Timestamp in milliseconds (inclusive).
* Only enforced in ProtoJSON.
*
* @private
*/
var timestampMsMax = /*@__PURE__*/ Date.parse("9999-12-31T23:59:59Z");
// node_modules/@bufbuild/protobuf/dist/esm/to-json.js
var LEGACY_REQUIRED = 3;
var IMPLICIT$1 = 2;
var jsonWriteDefaults = {
	alwaysEmitImplicit: false,
	enumAsInteger: false,
	useProtoFieldName: false
};
function makeWriteOptions(options) {
	return options ? Object.assign(Object.assign({}, jsonWriteDefaults), options) : jsonWriteDefaults;
}
/**
* Serialize the message to a JSON value, a JavaScript value that can be
* passed to JSON.stringify().
*/
function toJson(schema, message, options) {
	return compiledWriter(schema)(makeWriteOptions(options), message);
}
/**
* Serialize the message to a JSON string.
*/
function toJsonString(schema, message, options) {
	var _a;
	const jsonValue = toJson(schema, message, options);
	return JSON.stringify(jsonValue, null, (_a = options === null || options === void 0 ? void 0 : options.prettySpaces) !== null && _a !== void 0 ? _a : 0);
}
var compiledWriters = /* @__PURE__ */ new WeakMap();
/**
* Return the compiled encoder for a message, compiling it on first use.
*/
function compiledWriter(desc) {
	let compiled = compiledWriters.get(desc);
	if (compiled === void 0) compiled = compileMessage$1(desc);
	return compiled;
}
function compileMessage$1(desc) {
	const typeName = desc.typeName;
	const writeWkt = compileWkt$1(desc);
	if (writeWkt !== void 0) {
		const foreignField = desc.fields[0];
		const compiledWriter = (opts, message) => {
			if (message.$typeName !== typeName && foreignField !== void 0) throw new FieldError(foreignField, `cannot use ${foreignField} with message ${message.$typeName}`, "ForeignFieldError");
			return writeWkt(opts, message);
		};
		compiledWriters.set(desc, compiledWriter);
		return compiledWriter;
	}
	const sortedFields = desc.fields.concat().sort((a, b) => a.number - b.number);
	const foreignField = sortedFields[0];
	const fieldWriters = [];
	const compiledWriter = (opts, message) => {
		if (message.$typeName !== typeName && foreignField !== void 0) throw new FieldError(foreignField, `cannot use ${foreignField} with message ${message.$typeName}`, "ForeignFieldError");
		const json = {};
		for (let i = 0; i < fieldWriters.length; i++) fieldWriters[i](opts, message, json);
		if (opts.registry) writeExtensions(json, opts, opts.registry, message, desc);
		return json;
	};
	compiledWriters.set(desc, compiledWriter);
	for (const field of sortedFields) {
		const writeField = compileField(field);
		fieldWriters.push(field.jsonName === "__proto__" || field.name === "__proto__" ? writeOwnKeys(writeField) : writeField);
	}
	return compiledWriter;
}
/**
* Wrap a field encoder so that a JSON name or proto name of "__proto__" ends
* up as an own property. Assigning that key on a plain object hits the
* inherited accessor instead, and the field is silently lost. The encoder
* writes to a null-prototype object, where the key is ordinary, and the
* result is copied to the real output with setOwn().
*/
function writeOwnKeys(writeField) {
	return (opts, message, json) => {
		const tmp = Object.create(null);
		writeField(opts, message, tmp);
		for (const key of Object.keys(tmp)) setOwn(json, key, tmp[key]);
	};
}
/**
* Compile an encoder for a well-known type with a custom JSON representation,
* or return undefined for other messages.
*/
function compileWkt$1(desc) {
	if (!desc.typeName.startsWith("google.protobuf.")) return;
	switch (desc.typeName) {
		case "google.protobuf.Any": return (opts, message) => anyToJson(message, opts);
		case "google.protobuf.Timestamp": return (opts, message) => timestampToJson(message);
		case "google.protobuf.Duration": return (opts, message) => durationToJson(message);
		case "google.protobuf.FieldMask": return (opts, message) => fieldMaskToJson(message);
		case "google.protobuf.Struct": return (opts, message) => structToJson(message);
		case "google.protobuf.Value": return (opts, message) => valueToJson(message);
		case "google.protobuf.ListValue": return (opts, message) => listValueToJson(message);
		default:
			if (isWrapperDesc(desc)) {
				const valueField = desc.fields[0];
				const localName = valueField.localName;
				const zero = scalarZeroValue(valueField.scalar, false);
				const writeScalar = compileScalarValue(valueField);
				return (opts, message) => {
					const value = message[localName];
					return writeScalar(opts, value === void 0 ? zero : value);
				};
			}
			return;
	}
}
function compileField(field) {
	switch (field.fieldKind) {
		case "scalar":
		case "enum":
		case "message": return compileSingularField(field);
		case "list":
		case "map": {
			const writeValue = field.fieldKind == "list" ? compileListValue(field) : compileMapValue(field);
			const protoName = field.name;
			const jsonKey = field.jsonName;
			const localName = field.localName;
			return (opts, message, json) => {
				const value = writeValue(opts, message[localName]);
				if (value !== void 0) json[opts.useProtoFieldName ? protoName : jsonKey] = value;
			};
		}
	}
}
/**
* Compile an encoder for a singular field: the presence check, and the
* value encoder.
*/
function compileSingularField(field) {
	const writeValue = compileSingularValue(field);
	const protoName = field.name;
	const jsonKey = field.jsonName;
	const localName = field.localName;
	if (field.oneof) {
		const oneofLocalName = field.oneof.localName;
		return (opts, message, json) => {
			const oneof = message[oneofLocalName];
			if (oneof.case === localName) json[opts.useProtoFieldName ? protoName : jsonKey] = writeValue(opts, oneof.value);
		};
	}
	if (field.presence != IMPLICIT$1) {
		const requiredError = field.presence == LEGACY_REQUIRED ? `cannot encode ${field} to JSON: required field not set` : void 0;
		return (opts, message, json) => {
			const value = message[localName];
			if (value !== void 0 && Object.prototype.hasOwnProperty.call(message, localName)) json[opts.useProtoFieldName ? protoName : jsonKey] = writeValue(opts, value);
			else if (requiredError !== void 0) throw new Error(requiredError);
		};
	}
	if (field.fieldKind == "enum") {
		const zero = field.enum.values[0].number;
		return (opts, message, json) => {
			const value = message[localName];
			if (value !== zero || opts.alwaysEmitImplicit) json[opts.useProtoFieldName ? protoName : jsonKey] = writeValue(opts, value);
		};
	}
	switch (field.scalar) {
		case ScalarType.BOOL: return (opts, message, json) => {
			const value = message[localName];
			if (value !== false || opts.alwaysEmitImplicit) json[opts.useProtoFieldName ? protoName : jsonKey] = writeValue(opts, value);
		};
		case ScalarType.STRING: return (opts, message, json) => {
			const value = message[localName];
			if (value !== "" || opts.alwaysEmitImplicit) json[opts.useProtoFieldName ? protoName : jsonKey] = writeValue(opts, value);
		};
		case ScalarType.BYTES: return (opts, message, json) => {
			const value = message[localName];
			if (!(value instanceof Uint8Array) || value.byteLength > 0 || opts.alwaysEmitImplicit) json[opts.useProtoFieldName ? protoName : jsonKey] = writeValue(opts, value);
		};
		case ScalarType.DOUBLE:
		case ScalarType.FLOAT: return (opts, message, json) => {
			const value = message[localName];
			if (!Object.is(value, 0) || opts.alwaysEmitImplicit) json[opts.useProtoFieldName ? protoName : jsonKey] = writeValue(opts, value);
		};
		default: return (opts, message, json) => {
			const value = message[localName];
			if (value != 0 || opts.alwaysEmitImplicit) json[opts.useProtoFieldName ? protoName : jsonKey] = writeValue(opts, value);
		};
	}
}
/**
* Compile an encoder for the value of a field of any kind. Used for
* extension values.
*/
function compileFieldValue(field) {
	switch (field.fieldKind) {
		case "scalar":
		case "enum":
		case "message": return compileSingularValue(field);
		case "list": return compileListValue(field);
		case "map": return compileMapValue(field);
	}
}
/**
* Compile an encoder for the value of a singular field.
*/
function compileSingularValue(field) {
	switch (field.fieldKind) {
		case "scalar": return compileScalarValue(field);
		case "enum": return compileEnumValue(field);
		case "message": return compileMessageValue(field);
	}
}
/**
* Compile an encoder for the value of a message field.
*/
function compileMessageValue(field) {
	const { toMessage } = localMessageMapper(field);
	const writeMessage = compiledWriter(field.message);
	return (opts, value) => writeMessage(opts, toMessage(value));
}
/**
* Compile an encoder for a list field value. Returns undefined for an empty
* list, unless alwaysEmitImplicit is enabled.
*/
function compileListValue(field) {
	const writeItem = compileListItemValue(field);
	return (opts, value) => {
		const items = value;
		if (items.length == 0 && !opts.alwaysEmitImplicit) return;
		const jsonArray = [];
		for (let i = 0; i < items.length; i++) jsonArray.push(writeItem(opts, items[i]));
		return jsonArray;
	};
}
function compileListItemValue(field) {
	switch (field.listKind) {
		case "scalar": return compileScalarValue(field);
		case "enum": return compileEnumValue(field);
		case "message": return compileMessageValue(field);
	}
}
/**
* Compile an encoder for a map field value. Returns undefined for an empty
* map, unless alwaysEmitImplicit is enabled. Map keys are stored as object
* keys and are used as JSON keys as-is.
*/
function compileMapValue(field) {
	const writeMapValue = compileMapEntryValue(field);
	return (opts, value) => {
		const record = value;
		const keys = Object.keys(record);
		if (keys.length == 0 && !opts.alwaysEmitImplicit) return;
		const jsonObject = {};
		for (let i = 0; i < keys.length; i++) {
			const key = keys[i];
			setOwn(jsonObject, key, writeMapValue(opts, record[key]));
		}
		return jsonObject;
	};
}
function compileMapEntryValue(field) {
	switch (field.mapKind) {
		case "scalar": return compileScalarValue(field);
		case "enum": return compileEnumValue(field);
		case "message": return compileMessageValue(field);
	}
}
/**
* Compile an encoder for an enum value.
*/
function compileEnumValue(field) {
	const desc = field.enum;
	if (desc.typeName == "google.protobuf.NullValue") return (opts, value) => {
		if (typeof value != "number") throw errorEnumValue(desc, value);
		return null;
	};
	return (opts, value) => {
		var _a, _b;
		if (typeof value != "number") throw errorEnumValue(desc, value);
		if (opts.enumAsInteger) return value;
		return (_b = (_a = desc.value[value]) === null || _a === void 0 ? void 0 : _a.jsonName) !== null && _b !== void 0 ? _b : value;
	};
}
function errorEnumValue(desc, value) {
	return /* @__PURE__ */ new Error(`cannot encode ${desc} to JSON: expected number, got ${formatVal(value)}`);
}
/**
* Compile an encoder for a scalar value. Errors report the original field
* descriptor, which may be a list or map field for items of those fields.
*/
function compileScalarValue(field) {
	switch (field.scalar) {
		case ScalarType.INT32:
		case ScalarType.SFIXED32:
		case ScalarType.SINT32:
		case ScalarType.FIXED32:
		case ScalarType.UINT32: return (opts, value) => {
			if (typeof value != "number") throw errorScalarValue(field, value);
			return value;
		};
		case ScalarType.FLOAT:
		case ScalarType.DOUBLE: return (opts, value) => {
			if (typeof value != "number") throw errorScalarValue(field, value);
			if (Number.isNaN(value)) return "NaN";
			if (value === Number.POSITIVE_INFINITY) return "Infinity";
			if (value === Number.NEGATIVE_INFINITY) return "-Infinity";
			return value;
		};
		case ScalarType.STRING: return (opts, value) => {
			if (typeof value != "string") throw errorScalarValue(field, value);
			return value;
		};
		case ScalarType.BOOL: return (opts, value) => {
			if (typeof value != "boolean") throw errorScalarValue(field, value);
			return value;
		};
		case ScalarType.UINT64:
		case ScalarType.FIXED64:
		case ScalarType.INT64:
		case ScalarType.SFIXED64:
		case ScalarType.SINT64: return (opts, value) => {
			if (typeof value == "bigint" || typeof value == "string" || typeof value == "number" && Number.isInteger(value)) return value.toString();
			throw errorScalarValue(field, value);
		};
		case ScalarType.BYTES: return (opts, value) => {
			if (value instanceof Uint8Array) return base64Encode(value);
			throw errorScalarValue(field, value);
		};
	}
}
function errorScalarValue(field, value) {
	var _a;
	return /* @__PURE__ */ new Error(`cannot encode ${field} to JSON: ${(_a = checkField(field, value)) === null || _a === void 0 ? void 0 : _a.message}`);
}
/**
* Write extensions for unknown fields that are found in the registry.
*/
function writeExtensions(json, opts, registry, message, desc) {
	const unknown = message.$unknown;
	if (unknown === void 0) return;
	const tagSeen = /* @__PURE__ */ new Set();
	for (let i = 0; i < unknown.length; i++) {
		const { no } = unknown[i];
		if (!tagSeen.has(no)) {
			tagSeen.add(no);
			const extension = registry.getExtensionFor(desc, no);
			if (!extension) continue;
			const [container, field] = createExtensionContainer(extension, getExtension(message, extension));
			const local = container[unsafeLocal];
			const jsonValue = compileFieldValue(field)(opts, local[field.localName]);
			if (jsonValue !== void 0) json[extension.jsonName] = jsonValue;
		}
	}
}
function anyToJson(val, opts) {
	if (val.typeUrl === "") return {};
	const { registry } = opts;
	let message;
	let desc;
	if (registry) {
		message = anyUnpack(val, registry);
		if (message) desc = registry.getMessage(message.$typeName);
	}
	if (!desc || !message) throw new Error(`cannot encode message ${val.$typeName} to JSON: "${val.typeUrl}" is not in the type registry`);
	const json = hasCustomJsonRepresentation(desc) ? { value: compiledWriter(desc)(opts, message) } : compiledWriter(desc)(opts, message);
	json["@type"] = val.typeUrl;
	return json;
}
function durationToJson(val) {
	const seconds = Number(val.seconds);
	const nanos = val.nanos;
	if (seconds > 315576e6 || seconds < -315576e6) throw new Error(`cannot encode message ${val.$typeName} to JSON: value out of range`);
	if (seconds > 0 && nanos < 0 || seconds < 0 && nanos > 0) throw new Error(`cannot encode message ${val.$typeName} to JSON: nanos sign must match seconds sign`);
	let text = val.seconds.toString();
	if (nanos !== 0) {
		let nanosStr = Math.abs(nanos).toString();
		nanosStr = "0".repeat(9 - nanosStr.length) + nanosStr;
		if (nanosStr.substring(3) === "000000") nanosStr = nanosStr.substring(0, 3);
		else if (nanosStr.substring(6) === "000") nanosStr = nanosStr.substring(0, 6);
		text += "." + nanosStr;
		if (nanos < 0 && seconds == 0) text = "-" + text;
	}
	return text + "s";
}
function fieldMaskToJson(val) {
	return val.paths.map((p) => {
		if (protoSnakeCase(protoCamelCase(p)) !== p) throw new Error(`cannot encode message ${val.$typeName} to JSON: lowerCamelCase of path name "${p}" is irreversible`);
		return protoCamelCase(p);
	}).join(",");
}
function structToJson(val) {
	const json = {};
	const keys = Object.keys(val.fields);
	for (let i = 0; i < keys.length; i++) {
		const key = keys[i];
		setOwn(json, key, valueToJson(val.fields[key]));
	}
	return json;
}
function valueToJson(val) {
	switch (val.kind.case) {
		case "nullValue": return null;
		case "numberValue":
			if (!Number.isFinite(val.kind.value)) throw new Error(`${val.$typeName} cannot be NaN or Infinity`);
			return val.kind.value;
		case "boolValue": return val.kind.value;
		case "stringValue": return val.kind.value;
		case "structValue": return structToJson(val.kind.value);
		case "listValue": return listValueToJson(val.kind.value);
		default: throw new Error(`${val.$typeName} must have a value`);
	}
}
function listValueToJson(val) {
	return val.values.map(valueToJson);
}
function timestampToJson(val) {
	const ms = Number(val.seconds) * 1e3;
	if (ms < timestampMsMin || ms > timestampMsMax) throw new Error(`cannot encode message ${val.$typeName} to JSON: must be from 0001-01-01T00:00:00Z to 9999-12-31T23:59:59Z inclusive`);
	if (val.nanos < 0) throw new Error(`cannot encode message ${val.$typeName} to JSON: nanos must not be negative`);
	if (val.nanos > 999999999) throw new Error(`cannot encode message ${val.$typeName} to JSON: nanos must not be greater than 99999999`);
	let z = "Z";
	if (val.nanos > 0) {
		const nanosStr = (val.nanos + 1e9).toString().substring(1);
		if (nanosStr.substring(3) === "000000") z = "." + nanosStr.substring(0, 3) + "Z";
		else if (nanosStr.substring(6) === "000") z = "." + nanosStr.substring(0, 6) + "Z";
		else z = "." + nanosStr + "Z";
	}
	return new Date(ms).toISOString().replace(".000Z", z);
}
// node_modules/@bufbuild/protobuf/dist/esm/from-json.js
var IMPLICIT = 2;
function makeReadContext(options) {
	return Object.assign(Object.assign({
		ignoreUnknownFields: false,
		recursionLimit: 100
	}, options), { depth: 0 });
}
/**
* Parse a message from a JSON string.
*
* Duplicate keys are rejected.
*/
function fromJsonString(schema, json, options) {
	return fromJson(schema, parseJsonString(json, schema.typeName), options);
}
/**
* Parse a message from a JSON value.
*
* Duplicate keys are rejected, but a value parsed by JSON.parse has already
* dropped duplicates (the last one wins). Use `fromJsonString` for strict
* duplicate-key checking.
*/
function fromJson(schema, json, options) {
	const message = create(schema);
	readMessage(schema, message, json, options);
	return message;
}
/**
* Run the compiled decoder for the message, wrapping FieldErrors with the
* standard error message.
*/
function readMessage(schema, message, json, options) {
	try {
		compiledReader(schema)(message, json, makeReadContext(options));
	} catch (e) {
		if (isFieldError(e)) throw new Error(`cannot decode ${e.field()} from JSON: ${e.message}`, { cause: e });
		throw e;
	}
}
var compiledReaders = /* @__PURE__ */ new WeakMap();
/**
* Return the compiled decoder for a message, compiling it on first use.
*/
function compiledReader(desc) {
	let compiled = compiledReaders.get(desc);
	if (compiled === void 0) compiled = compileMessage(desc);
	return compiled;
}
function compileMessage(desc) {
	const descString = String(desc);
	const readWkt = compileWkt(desc);
	if (readWkt !== void 0) {
		const compiled = (message, json, ctx) => {
			if (++ctx.depth > ctx.recursionLimit) throw new Error(`cannot decode ${descString} from JSON: maximum recursion depth of ${ctx.recursionLimit} reached`);
			readWkt(message, json, ctx);
			ctx.depth--;
		};
		compiledReaders.set(desc, compiled);
		return compiled;
	}
	const typeName = desc.typeName;
	const fieldsByJsonKey = /* @__PURE__ */ new Map();
	const compiled = (message, json, ctx) => {
		var _a;
		if (++ctx.depth > ctx.recursionLimit) throw new Error(`cannot decode ${descString} from JSON: maximum recursion depth of ${ctx.recursionLimit} reached`);
		if (json == null || Array.isArray(json) || typeof json != "object") throw new Error(`cannot decode ${descString} from JSON: ${formatVal(json)}`);
		const oneofSeen = /* @__PURE__ */ new Map();
		const fieldSeen = /* @__PURE__ */ new Set();
		const jsonKeys = Object.keys(json);
		for (let i = 0; i < jsonKeys.length; i++) {
			const jsonKey = jsonKeys[i];
			const jsonValue = json[jsonKey];
			const entry = fieldsByJsonKey.get(jsonKey);
			if (entry !== void 0) {
				const field = entry.field;
				if (fieldSeen.has(field)) throw new FieldError(field, "set multiple times");
				fieldSeen.add(field);
				if (entry.oneofScalarNullSkip && jsonValue === null) continue;
				if (entry.oneof) {
					const seen = oneofSeen.get(entry.oneof);
					if (seen !== void 0) throw new FieldError(entry.oneof, `oneof set multiple times by ${seen.name} and ${field.name}`);
					oneofSeen.set(entry.oneof, field);
				}
				entry.read(message, jsonValue, ctx);
			} else {
				const extension = jsonKey.startsWith("[") && jsonKey.endsWith("]") ? (_a = ctx.registry) === null || _a === void 0 ? void 0 : _a.getExtension(jsonKey.substring(1, jsonKey.length - 1)) : void 0;
				if ((extension === null || extension === void 0 ? void 0 : extension.extendee.typeName) == typeName) {
					const [container, field, get] = createExtensionContainer(extension);
					compileFieldReader(field)(container[unsafeLocal], jsonValue, ctx);
					setExtension(message, extension, get());
				}
				if (extension === void 0 && !ctx.ignoreUnknownFields) throw new Error(`cannot decode ${descString} from JSON: key "${jsonKey}" is unknown`);
			}
		}
		ctx.depth--;
	};
	compiledReaders.set(desc, compiled);
	for (const field of desc.fields) {
		const entry = {
			read: compileFieldReader(field),
			field,
			oneof: field.oneof,
			oneofScalarNullSkip: field.oneof !== void 0 && field.fieldKind == "scalar"
		};
		fieldsByJsonKey.set(field.name, entry).set(field.jsonName, entry);
	}
	return compiled;
}
/**
* Compile a decoder for a well-known type with a custom JSON representation,
* or return undefined for other messages. The recursion limit is enforced by
* the caller.
*/
function compileWkt(desc) {
	if (!desc.typeName.startsWith("google.protobuf.")) return;
	switch (desc.typeName) {
		case "google.protobuf.Any": return (message, json, ctx) => anyFromJson(message, json, ctx);
		case "google.protobuf.Timestamp": return (message, json) => timestampFromJson(message, json);
		case "google.protobuf.Duration": return (message, json) => durationFromJson(message, json);
		case "google.protobuf.FieldMask": return (message, json) => fieldMaskFromJson(message, json);
		case "google.protobuf.Struct": return (message, json, ctx) => structFromJson(message, json, ctx);
		case "google.protobuf.Value": return (message, json, ctx) => valueFromJson(message, json, ctx);
		case "google.protobuf.ListValue": return (message, json, ctx) => listValueFromJson(message, json, ctx);
		default:
			if (isWrapperDesc(desc)) {
				const valueField = desc.fields[0];
				const localName = valueField.localName;
				const scalar = valueField.scalar;
				const longAsString = valueField.longAsString;
				const readScalar = compileScalarConverter(valueField);
				return (message, json) => {
					if (json === null) message[localName] = scalarZeroValue(scalar, longAsString);
					else message[localName] = readScalar(json);
				};
			}
			return;
	}
}
function compileFieldReader(field) {
	switch (field.fieldKind) {
		case "scalar": return compileScalarFieldReader(field);
		case "enum": return compileEnumFieldReader(field);
		case "message": return compileMessageFieldReader(field);
		case "list": return compileListFieldReader(field);
		case "map": return compileMapFieldReader(field);
	}
}
function compileScalarFieldReader(field) {
	const readScalar = compileScalarConverter(field);
	const localName = field.localName;
	if (field.oneof) {
		const oneofLocalName = field.oneof.localName;
		return (message, json) => {
			message[oneofLocalName] = {
				case: localName,
				value: readScalar(json)
			};
		};
	}
	const clear = compileClear(field);
	return (message, json) => {
		if (json === null) clear(message);
		else message[localName] = readScalar(json);
	};
}
/**
* Compile a function that resets the field to unset, mirroring the clear
* operation of the reflect API for fields that are not part of a oneof.
*/
function compileClear(field) {
	const localName = field.localName;
	if (field.presence != IMPLICIT) return (message) => {
		delete message[localName];
	};
	if (field.fieldKind == "enum") {
		const zero = field.enum.values[0].number;
		return (message) => {
			message[localName] = zero;
		};
	}
	const scalar = field.scalar;
	const longAsString = field.longAsString;
	return (message) => {
		message[localName] = scalarZeroValue(scalar, longAsString);
	};
}
function compileEnumFieldReader(field) {
	const readEnumValue = compileEnumConverter(field.enum);
	const checkEnum = compileEnumCheck(field.enum);
	const localName = field.localName;
	const nullResets = field.enum.typeName != "google.protobuf.NullValue";
	if (field.oneof) {
		const oneofLocalName = field.oneof.localName;
		return (message, json, ctx) => {
			if (json === null && nullResets) {
				if (message[oneofLocalName].case === localName) message[oneofLocalName] = { case: void 0 };
				return;
			}
			const value = readEnumValue(json, ctx.ignoreUnknownFields);
			if (value === tokenIgnoredUnknownEnum) return;
			const check = checkEnum(value);
			if (check !== true) throw new FieldError(field, reasonSingular(field, value, check));
			message[oneofLocalName] = {
				case: localName,
				value
			};
		};
	}
	const clear = compileClear(field);
	return (message, json, ctx) => {
		if (json === null && nullResets) {
			clear(message);
			return;
		}
		const value = readEnumValue(json, ctx.ignoreUnknownFields);
		if (value === tokenIgnoredUnknownEnum) return;
		const check = checkEnum(value);
		if (check !== true) throw new FieldError(field, reasonSingular(field, value, check));
		message[localName] = value;
	};
}
function compileMessageFieldReader(field) {
	const localName = field.localName;
	const { toMessage, toLocal } = localMessageMapper(field);
	const readChild = compiledReader(field.message);
	const nullResets = field.message.typeName != "google.protobuf.Value";
	if (field.oneof) {
		const oneofLocalName = field.oneof.localName;
		return (message, json, ctx) => {
			const oneof = message[oneofLocalName];
			if (json === null && nullResets) {
				if (oneof.case === localName) message[oneofLocalName] = { case: void 0 };
				return;
			}
			const child = toMessage(oneof.case === localName ? oneof.value : void 0);
			readChild(child, json, ctx);
			message[oneofLocalName] = {
				case: localName,
				value: toLocal(child)
			};
		};
	}
	return (message, json, ctx) => {
		if (json === null && nullResets) {
			delete message[localName];
			return;
		}
		const child = toMessage(message[localName]);
		readChild(child, json, ctx);
		message[localName] = toLocal(child);
	};
}
function compileListFieldReader(field) {
	const localName = field.localName;
	const readItem = compileListItemReader(field);
	return (message, json, ctx) => {
		if (json === null) return;
		if (!Array.isArray(json)) throw new FieldError(field, "expected Array, got " + formatVal(json));
		const items = message[localName];
		for (let i = 0; i < json.length; i++) {
			const value = readItem(json[i], ctx, items.length);
			if (value !== tokenIgnoredUnknownEnum) items.push(value);
		}
	};
}
/**
* Compile a decoder for a list item. The index is only used in errors, and
* accounts for previously merged items.
*/
function compileListItemReader(field) {
	switch (field.listKind) {
		case "scalar": {
			const parseScalar = compileScalarParse(field);
			const checkValue = checkScalarValue(field.scalar);
			const toLocal = compileScalarToLocal(field);
			return (json, ctx, index) => {
				if (json === null) throw new FieldError(field, "list item must not be null");
				const value = parseScalar(json);
				const check = checkValue(value);
				if (check !== true) throw new FieldError(field, `list item #${index + 1}: ${reasonSingular(field, value, check)}`);
				return toLocal(value);
			};
		}
		case "enum": {
			const readEnumValue = compileEnumConverter(field.enum);
			const checkEnum = compileEnumCheck(field.enum);
			const nullResets = field.enum.typeName != "google.protobuf.NullValue";
			return (json, ctx, index) => {
				if (json === null && nullResets) throw new FieldError(field, "list item must not be null");
				const value = readEnumValue(json, ctx.ignoreUnknownFields);
				if (value === tokenIgnoredUnknownEnum) return value;
				const check = checkEnum(value);
				if (check !== true) throw new FieldError(field, `list item #${index + 1}: ${reasonSingular(field, value, check)}`);
				return value;
			};
		}
		case "message": {
			const { toMessage, toLocal } = localMessageMapper(field);
			const readChild = compiledReader(field.message);
			const nullResets = field.message.typeName != "google.protobuf.Value";
			return (json, ctx) => {
				if (json === null && nullResets) throw new FieldError(field, "list item must not be null");
				const child = toMessage(void 0);
				readChild(child, json, ctx);
				return toLocal(child);
			};
		}
	}
}
function compileMapFieldReader(field) {
	const localName = field.localName;
	const mapKey = field.mapKey;
	const parseMapKey = compileMapKeyParse(mapKey);
	const checkMapKey = checkScalarValue(mapKey);
	let parseValue;
	let checkValue;
	let toLocalValue = (value) => value;
	let nullResets = true;
	switch (field.mapKind) {
		case "scalar":
			parseValue = compileScalarParse(field);
			checkValue = checkScalarValue(field.scalar);
			toLocalValue = compileScalarToLocal(field);
			break;
		case "enum": {
			const readEnumValue = compileEnumConverter(field.enum);
			parseValue = (json, ctx) => readEnumValue(json, ctx.ignoreUnknownFields);
			checkValue = compileEnumCheck(field.enum);
			nullResets = field.enum.typeName != "google.protobuf.NullValue";
			break;
		}
		case "message": {
			const { toMessage, toLocal } = localMessageMapper(field);
			const readChild = compiledReader(field.message);
			nullResets = field.message.typeName != "google.protobuf.Value";
			parseValue = (json, ctx) => {
				const child = toMessage(void 0);
				readChild(child, json, ctx);
				return toLocal(child);
			};
			break;
		}
	}
	return (message, json, ctx) => {
		if (json === null) return;
		if (typeof json != "object" || Array.isArray(json)) throw new FieldError(field, "expected object, got " + formatVal(json));
		const record = message[localName];
		const seen = /* @__PURE__ */ new Set();
		const jsonMapKeys = Object.keys(json);
		for (let i = 0; i < jsonMapKeys.length; i++) {
			const jsonMapKey = jsonMapKeys[i];
			const jsonMapValue = json[jsonMapKey];
			const key = parseMapKey(jsonMapKey);
			if (seen.has(key)) throw new FieldError(field, `duplicate map key "${jsonMapKey}"`);
			seen.add(key);
			if (jsonMapValue === null && nullResets) throw new FieldError(field, "map value must not be null");
			const value = parseValue(jsonMapValue, ctx);
			if (value === tokenIgnoredUnknownEnum) continue;
			const checkKey = checkMapKey(key);
			if (checkKey !== true) throw new FieldError(field, `invalid map key: ${reasonSingular({ scalar: mapKey }, key, checkKey)}`);
			if (checkValue !== void 0) {
				const check = checkValue(value);
				if (check !== true) throw new FieldError(field, `map entry ${formatVal(key)}: ${reasonSingular(field, value, check)}`);
			}
			setOwn(record, key, toLocalValue(value));
		}
	};
}
var tokenIgnoredUnknownEnum = Symbol();
/**
* Compile a converter from a JSON value to an enum value. JSON null returns
* the enum's first value. With ignoreUnknownFields false, unknown string
* values raise an error; with true, they return tokenIgnoredUnknownEnum.
* The value is not checked against the enum's values, see compileEnumCheck.
*/
function compileEnumConverter(desc) {
	const zero = desc.values[0].number;
	const numbers = /* @__PURE__ */ new Map();
	for (const value of desc.values) numbers.set(value.jsonName, value.number);
	for (const value of desc.values) numbers.set(value.name, value.number);
	return (json, ignoreUnknownFields) => {
		if (json === null) return zero;
		switch (typeof json) {
			case "number":
				if (Number.isInteger(json)) return json;
				break;
			case "string": {
				const number = numbers.get(json);
				if (number !== void 0) return number;
				if (ignoreUnknownFields) return tokenIgnoredUnknownEnum;
				break;
			}
		}
		throw new Error(`cannot decode ${desc} from JSON: ${formatVal(json)}`);
	};
}
/**
* Compile the check that the reflect API performs for enum values: open
* enums accept any int32 value, closed enums accept only declared values.
*/
function compileEnumCheck(desc) {
	if (desc.open) return checkScalarValue(ScalarType.INT32);
	const values = desc.values;
	return (value) => values.some((v) => v.number === value);
}
/**
* Compile a converter from a JSON value to the local representation of a
* scalar, fusing JSON parsing, the validation of the reflect API, and the
* conversion to the local 64-bit integer representation.
*/
function compileScalarConverter(field) {
	const parseScalar = compileScalarParse(field);
	const checkValue = checkScalarValue(field.scalar);
	const toLocal = compileScalarToLocal(field);
	return (json) => {
		const value = parseScalar(json);
		const check = checkValue(value);
		if (check !== true) throw new FieldError(field, reasonSingular(field, value, check));
		return toLocal(value);
	};
}
/**
* Compile the JSON-specific parsing step for a scalar value: the special
* string values of float and double, string-encoded numbers, and base64
* bytes. Returns the input unchanged if the JSON value cannot be converted;
* the validation step raises an error for it.
*/
function compileScalarParse(field) {
	switch (field.scalar) {
		case ScalarType.DOUBLE:
		case ScalarType.FLOAT: return (json) => {
			if (json === "NaN") return NaN;
			if (json === "Infinity") return Number.POSITIVE_INFINITY;
			if (json === "-Infinity") return Number.NEGATIVE_INFINITY;
			if (typeof json == "number") {
				if (Number.isNaN(json)) throw new FieldError(field, "unexpected NaN number");
				if (!Number.isFinite(json)) throw new FieldError(field, "unexpected infinite number");
				return json;
			}
			if (typeof json == "string") {
				if (json === "") return json;
				if (json.trim().length !== json.length) return json;
				const float = Number(json);
				if (!Number.isFinite(float)) return json;
				return float;
			}
			return json;
		};
		case ScalarType.INT32:
		case ScalarType.FIXED32:
		case ScalarType.SFIXED32:
		case ScalarType.SINT32:
		case ScalarType.UINT32: return int32FromJson;
		case ScalarType.BYTES: return (json) => {
			if (typeof json == "string") {
				if (json === "") return /* @__PURE__ */ new Uint8Array(0);
				try {
					return base64Decode(json);
				} catch (e) {
					throw new FieldError(field, e instanceof Error ? e.message : String(e));
				}
			}
			return json;
		};
		default: return (json) => json;
	}
}
/**
* Compile the conversion of a validated scalar value to its local
* representation: 64-bit integers become bigint, or string with the
* longAsString option.
*/
function compileScalarToLocal(field) {
	const longAsString = field.fieldKind !== "map" && field.longAsString;
	switch (field.scalar) {
		case ScalarType.INT64:
		case ScalarType.SFIXED64:
		case ScalarType.SINT64:
			if (longAsString) return (value) => String(value);
			return (value) => typeof value == "string" || typeof value == "number" ? protoInt64.parse(value) : value;
		case ScalarType.FIXED64:
		case ScalarType.UINT64:
			if (longAsString) return (value) => String(value);
			return (value) => typeof value == "string" || typeof value == "number" ? protoInt64.uParse(value) : value;
		default: return (value) => value;
	}
}
/**
* Return a parser from a JSON value to a map key for the given key type.
* Canonicalizes 64-bit integers given as string, so that "01" and "1" are
* one key, and duplicates can raise an error.
* The parser returns the input if the JSON value cannot be converted.
*/
function compileMapKeyParse(type) {
	switch (type) {
		case ScalarType.BOOL: return (jsonString) => {
			switch (jsonString) {
				case "true": return true;
				case "false": return false;
			}
			return jsonString;
		};
		case ScalarType.INT32:
		case ScalarType.FIXED32:
		case ScalarType.UINT32:
		case ScalarType.SFIXED32:
		case ScalarType.SINT32: return int32FromJson;
		case ScalarType.INT64:
		case ScalarType.SINT64:
		case ScalarType.SFIXED64:
		case ScalarType.UINT64:
		case ScalarType.FIXED64: return (jsonString) => /^-?0+$/.test(jsonString) ? "0" : jsonString.replace(/^(-?)0+(?=\d)/, "$1");
		default: return (jsonString) => jsonString;
	}
}
/**
* Try to parse a JSON value to a 32-bit integer for the reflect API.
*
* Returns the input if the JSON value cannot be converted.
*/
function int32FromJson(json) {
	if (typeof json == "string") {
		if (json === "") return json;
		if (json.trim().length !== json.length) return json;
		const num = Number(json);
		if (Number.isNaN(num)) return json;
		return num;
	}
	return json;
}
/**
* Parse a JSON string, rejecting duplicate object keys (which JSON.parse would
* otherwise silently merge).
*/
function parseJsonString(jsonString, typeName) {
	let json;
	try {
		json = JSON.parse(jsonString);
	} catch (e) {
		const message = e instanceof Error ? e.message : String(e);
		throw new Error(`cannot decode message ${typeName} from JSON: ${message}`, { cause: e });
	}
	checkDuplicateKeys(jsonString, typeName);
	return json;
}
/**
* Scan a JSON string for duplicate object member names at any depth, throwing
* if any are found. JSON.parse() silently keeps the last of duplicate keys, so
* this raw-string scan is the only way to reject them. It must only be called
* with a string that JSON.parse() has already accepted, so it can assume the
* input is well-formed.
*/
function checkDuplicateKeys(jsonString, typeName) {
	const stack = [];
	let expectKey = false;
	let i = 0;
	while (i < jsonString.length) switch (jsonString[i]) {
		case "{":
			stack.push(/* @__PURE__ */ new Set());
			expectKey = true;
			i++;
			break;
		case "[":
			stack.push(null);
			expectKey = false;
			i++;
			break;
		case "}":
		case "]":
			stack.pop();
			expectKey = false;
			i++;
			break;
		case ",":
			expectKey = stack[stack.length - 1] != null;
			i++;
			break;
		case ":":
			expectKey = false;
			i++;
			break;
		case "\"": {
			const open = i++;
			let escaped = false;
			while (i < jsonString.length) {
				if (jsonString[i] == "\\") {
					escaped = true;
					i += 2;
					continue;
				}
				if (jsonString[i] == "\"") break;
				i++;
			}
			const close = i++;
			const seen = stack[stack.length - 1];
			if (expectKey && seen) {
				const name = escaped ? JSON.parse(jsonString.substring(open, close + 1)) : jsonString.substring(open + 1, close);
				if (seen.has(name)) throw new Error(`cannot decode message ${typeName} from JSON: duplicate object key "${name}"`);
				seen.add(name);
			}
			expectKey = false;
			break;
		}
		default: i++;
	}
}
function anyFromJson(any, json, ctx) {
	var _a;
	if (json === null || Array.isArray(json) || typeof json != "object") throw new Error(`cannot decode message ${any.$typeName} from JSON: expected object but got ${formatVal(json)}`);
	if (Object.keys(json).length == 0) return;
	const typeUrl = json["@type"];
	if (typeof typeUrl != "string" || typeUrl == "") throw new Error(`cannot decode message ${any.$typeName} from JSON: "@type" is empty`);
	const typeName = typeUrl.includes("/") ? typeUrl.substring(typeUrl.lastIndexOf("/") + 1) : typeUrl;
	if (!typeName.length) throw new Error(`cannot decode message ${any.$typeName} from JSON: "@type" is invalid`);
	const desc = (_a = ctx.registry) === null || _a === void 0 ? void 0 : _a.getMessage(typeName);
	if (!desc) throw new Error(`cannot decode message ${any.$typeName} from JSON: ${typeUrl} is not in the type registry`);
	const message = create(desc);
	if (hasCustomJsonRepresentation(desc) && Object.prototype.hasOwnProperty.call(json, "value")) compiledReader(desc)(message, json.value, ctx);
	else {
		const copy = {};
		for (const key of Object.keys(json)) if (key !== "@type") setOwn(copy, key, json[key]);
		compiledReader(desc)(message, copy, ctx);
	}
	anyPack(desc, message, any);
}
function timestampFromJson(timestamp, json) {
	if (typeof json !== "string") throw new Error(`cannot decode message ${timestamp.$typeName} from JSON: ${formatVal(json)}`);
	const matches = json.match(/^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\.([0-9]{1,9}))?(?:Z|([+-][0-9][0-9]:[0-9][0-9]))$/);
	if (!matches) throw new Error(`cannot decode message ${timestamp.$typeName} from JSON: invalid RFC 3339 string`);
	const ms = Date.parse(matches[1] + "-" + matches[2] + "-" + matches[3] + "T" + matches[4] + ":" + matches[5] + ":" + matches[6] + (matches[8] ? matches[8] : "Z"));
	if (Number.isNaN(ms)) throw new Error(`cannot decode message ${timestamp.$typeName} from JSON: invalid RFC 3339 string`);
	if (ms < timestampMsMin || ms > timestampMsMax) throw new Error(`cannot decode message ${timestamp.$typeName} from JSON: must be from 0001-01-01T00:00:00Z to 9999-12-31T23:59:59Z inclusive`);
	timestamp.seconds = protoInt64.parse(ms / 1e3);
	timestamp.nanos = 0;
	if (matches[7]) timestamp.nanos = parseInt("1" + matches[7] + "0".repeat(9 - matches[7].length)) - 1e9;
}
function durationFromJson(duration, json) {
	if (typeof json !== "string") throw new Error(`cannot decode message ${duration.$typeName} from JSON: ${formatVal(json)}`);
	const match = json.match(/^(-?[0-9]+)(?:\.([0-9]+))?s/);
	if (match === null) throw new Error(`cannot decode message ${duration.$typeName} from JSON: ${formatVal(json)}`);
	const longSeconds = Number(match[1]);
	if (longSeconds > 315576e6 || longSeconds < -315576e6) throw new Error(`cannot decode message ${duration.$typeName} from JSON: ${formatVal(json)}`);
	duration.seconds = protoInt64.parse(longSeconds);
	if (typeof match[2] !== "string") return;
	const nanosStr = match[2] + "0".repeat(9 - match[2].length);
	duration.nanos = parseInt(nanosStr);
	if (longSeconds < 0 || Object.is(longSeconds, -0)) duration.nanos = -duration.nanos;
}
function fieldMaskFromJson(fieldMask, json) {
	if (typeof json !== "string") throw new Error(`cannot decode message ${fieldMask.$typeName} from JSON: ${formatVal(json)}`);
	if (json === "") return;
	fieldMask.paths = json.split(",").map((path) => {
		if (path.includes("_")) throw new Error(`cannot decode message ${fieldMask.$typeName} from JSON: path names must be lowerCamelCase`);
		return protoSnakeCase(path);
	});
}
function structFromJson(struct, json, ctx) {
	if (typeof json != "object" || json == null || Array.isArray(json)) throw new Error(`cannot decode message ${struct.$typeName} from JSON ${formatVal(json)}`);
	const keys = Object.keys(json);
	for (let i = 0; i < keys.length; i++) {
		const key = keys[i];
		const parsedValue = create(ValueSchema);
		valueFromJson(parsedValue, json[key], ctx);
		setOwn(struct.fields, key, parsedValue);
	}
}
function valueFromJson(value, json, ctx) {
	if (++ctx.depth > ctx.recursionLimit) throw new Error(`cannot decode ${value.$typeName} from JSON: maximum recursion depth of ${ctx.recursionLimit} reached`);
	switch (typeof json) {
		case "number":
			value.kind = {
				case: "numberValue",
				value: json
			};
			break;
		case "string":
			value.kind = {
				case: "stringValue",
				value: json
			};
			break;
		case "boolean":
			value.kind = {
				case: "boolValue",
				value: json
			};
			break;
		case "object":
			if (json === null) value.kind = {
				case: "nullValue",
				value: NullValue.NULL_VALUE
			};
			else if (Array.isArray(json)) {
				const listValue = create(ListValueSchema);
				listValueFromJson(listValue, json, ctx);
				value.kind = {
					case: "listValue",
					value: listValue
				};
			} else {
				const struct = create(StructSchema);
				structFromJson(struct, json, ctx);
				value.kind = {
					case: "structValue",
					value: struct
				};
			}
			break;
		default: throw new Error(`cannot decode message ${value.$typeName} from JSON ${formatVal(json)}`);
	}
	ctx.depth--;
	return value;
}
function listValueFromJson(listValue, json, ctx) {
	if (!Array.isArray(json)) throw new Error(`cannot decode message ${listValue.$typeName} from JSON ${formatVal(json)}`);
	for (let i = 0; i < json.length; i++) {
		const value = create(ValueSchema);
		valueFromJson(value, json[i], ctx);
		listValue.values.push(value);
	}
}
// node_modules/@connectrpc/connect/dist/esm/protocol-connect/code-string.js
/**
* codeToString returns the string representation of a Code.
*
* @private Internal code, does not follow semantic versioning.
*/
function codeToString(value) {
	const name = Code[value];
	if (typeof name != "string") return value.toString();
	return name[0].toLowerCase() + name.substring(1).replace(/[A-Z]/g, (c) => "_" + c.toLowerCase());
}
// node_modules/@connectrpc/connect/dist/esm/connect-error.js
/**
* ConnectError captures four pieces of information: a Code, an error
* message, an optional cause of the error, and an optional collection of
* arbitrary Protobuf messages called  "details".
*
* Because developer tools typically show just the error message, we prefix
* it with the status code, so that the most important information is always
* visible immediately.
*
* Error details are wrapped with google.protobuf.Any on the wire, so that
* a server or middleware can attach arbitrary data to an error. Use the
* method findDetails() to retrieve the details.
*/
var ConnectError = class ConnectError extends Error {
	/**
	* Create a new ConnectError.
	* If no code is provided, code "unknown" is used.
	* Outgoing details are only relevant for the server side - a service may
	* raise an error with details, and it is up to the protocol implementation
	* to encode and send the details along with the error.
	*/
	constructor(message, code = Code.Unknown, metadata, outgoingDetails, cause) {
		super(createMessage(message, code));
		this.name = "ConnectError";
		/**
		* @private Internal field, indicates whether this error was parsed from the
		* wire by a Connect client, as opposed to being created by application code.
		*
		* Do not set this field in application code.
		*/
		this.isWireError = false;
		Object.setPrototypeOf(this, new.target.prototype);
		this.rawMessage = message;
		this.code = code;
		this.metadata = new Headers(metadata !== null && metadata !== void 0 ? metadata : {});
		this.details = outgoingDetails !== null && outgoingDetails !== void 0 ? outgoingDetails : [];
		this.cause = cause;
	}
	/**
	* Convert any value - typically a caught error into a ConnectError,
	* following these rules:
	* - If the value is already a ConnectError, return it as is.
	* - If the value is an AbortError or TimeoutError from the fetch API, return
	*   the message of the error with code Canceled.
	* - For other Errors, return the error message with code Unknown by default.
	* - For other values, return the values String representation as a message,
	*   with the code Unknown by default.
	* The original value will be used for the "cause" property for the new
	* ConnectError.
	*/
	static from(reason, code = Code.Unknown) {
		if (reason instanceof ConnectError) return reason;
		if (reason instanceof Error) {
			if (reason.name == "AbortError" || reason.name == "TimeoutError") return new ConnectError(reason.message, Code.Canceled);
			return new ConnectError(reason.message, code, void 0, void 0, reason);
		}
		return new ConnectError(String(reason), code, void 0, void 0, reason);
	}
	static [Symbol.hasInstance](v) {
		if (!(v instanceof Error)) return false;
		if (Object.getPrototypeOf(v) === ConnectError.prototype) return true;
		return v.name === "ConnectError" && "code" in v && typeof v.code === "number" && "metadata" in v && "details" in v && Array.isArray(v.details) && "rawMessage" in v && typeof v.rawMessage == "string" && "cause" in v;
	}
	findDetails(typeOrRegistry) {
		const registry = typeOrRegistry.kind === "message" ? { getMessage: (typeName) => typeName === typeOrRegistry.typeName ? typeOrRegistry : void 0 } : typeOrRegistry;
		const details = [];
		for (const data of this.details) {
			if ("desc" in data) {
				if (registry.getMessage(data.desc.typeName)) details.push(create(data.desc, data.value));
				continue;
			}
			const desc = registry.getMessage(data.type);
			if (desc) try {
				details.push(fromBinary(desc, data.value));
			} catch (_) {}
		}
		return details;
	}
};
/**
* Create an error message, prefixing the given code.
*/
function createMessage(message, code) {
	return message.length ? `[${codeToString(code)}] ${message}` : `[${codeToString(code)}]`;
}
// node_modules/@connectrpc/connect/dist/esm/http-headers.js
function decodeBinaryHeader(value, desc, options) {
	try {
		const bytes = base64Decode(value);
		if (desc) return fromBinary(desc, bytes, options);
		return bytes;
	} catch (e) {
		throw ConnectError.from(e, Code.DataLoss);
	}
}
// node_modules/@connectrpc/connect/dist/esm/any-client.js
/**
* Create any client for the given service.
*
* The given createMethod function is called for each method definition
* of the service. The function it returns is added to the client object
* as a method.
*/
function makeAnyClient(service, createMethod) {
	const client = {};
	for (const desc of service.methods) {
		const method = createMethod(desc);
		if (method != null) client[desc.localName] = method;
	}
	return client;
}
// node_modules/@connectrpc/connect/dist/esm/protocol/limit-io.js
/**
* Raise an error ResourceExhausted if more than readMaxBytes are read.
*
* @private Internal code, does not follow semantic versioning.
*/
function assertReadMaxBytes(readMaxBytes, bytesRead, totalSizeKnown = false) {
	if (bytesRead > readMaxBytes) {
		let message = `message size is larger than configured readMaxBytes ${readMaxBytes}`;
		if (totalSizeKnown) message = `message size ${bytesRead} is larger than configured readMaxBytes ${readMaxBytes}`;
		throw new ConnectError(message, Code.ResourceExhausted);
	}
}
// node_modules/@connectrpc/connect/dist/esm/protocol/envelope.js
/**
* Create an EnvelopeDecoder. The `readMaxBytes` argument limits the maximum
* size for individual messages.
*
* @private Internal code, does not follow semantic versioning.
*/
function createEnvelopeDecoder(readMaxBytes) {
	return new EnvelopeDecoderImpl(readMaxBytes);
}
var EnvelopeDecoderImpl = class {
	constructor(readMaxBytes) {
		this.readMaxBytes = readMaxBytes;
		this.header = /* @__PURE__ */ new Uint8Array(5);
		this.headerView = new DataView(this.header.buffer);
		this.buf = [];
	}
	get byteLength() {
		return this.buf.reduce((a, b) => a + b.byteLength, 0);
	}
	decode(chunk) {
		this.buf.push(chunk);
		const envs = [];
		for (;;) {
			let env = this.pop();
			if (!env) break;
			envs.push(env);
		}
		return envs;
	}
	pop() {
		if (!this.env) {
			this.env = this.head();
			if (!this.env) return;
		}
		if (this.cons(this.env.data)) {
			const env = this.env;
			this.env = void 0;
			return env;
		}
	}
	head() {
		if (!this.cons(this.header)) return;
		const flags = this.headerView.getUint8(0);
		const length = this.headerView.getUint32(1);
		assertReadMaxBytes(this.readMaxBytes, length, true);
		return {
			flags,
			data: new Uint8Array(length)
		};
	}
	cons(target) {
		const wantLength = target.byteLength;
		if (this.byteLength < wantLength) return false;
		let offset = 0;
		while (offset < wantLength) {
			const chunk = this.buf.shift();
			if (chunk.byteLength > wantLength - offset) {
				target.set(chunk.subarray(0, wantLength - offset), offset);
				this.buf.unshift(chunk.subarray(wantLength - offset));
				offset += wantLength - offset;
			} else {
				target.set(chunk, offset);
				offset += chunk.byteLength;
			}
		}
		return true;
	}
};
/**
* Create a WHATWG ReadableStream of enveloped messages from a ReadableStream
* of bytes.
*
* Ideally, this would simply be a TransformStream, but ReadableStream.pipeThrough
* does not have the necessary availability at this time.
*
* @private Internal code, does not follow semantic versioning.
*/
function createEnvelopeReadableStream(stream) {
	let reader;
	const buffer = createEnvelopeDecoder(4294967295);
	return new ReadableStream({
		start() {
			reader = stream.getReader();
		},
		async pull(controller) {
			let enqueuedOnce = false;
			while (!enqueuedOnce) {
				const result = await reader.read();
				if (result.done) {
					if (buffer.byteLength > 0) controller.error(new ConnectError("protocol error: incomplete envelope", Code.InvalidArgument));
					controller.close();
				} else for (const env of buffer.decode(result.value)) {
					controller.enqueue(env);
					enqueuedOnce = true;
				}
			}
		}
	});
}
/**
* Encode a single enveloped message.
*
* @private Internal code, does not follow semantic versioning.
*/
function encodeEnvelope(flags, data) {
	const bytes = new Uint8Array(data.length + 5);
	bytes.set(data, 5);
	const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	v.setUint8(0, flags);
	v.setUint32(1, data.length);
	return bytes;
}
// node_modules/@connectrpc/connect/dist/esm/protocol/async-iterable.js
var __asyncValues$1 = function(o) {
	if (!Symbol.asyncIterator) throw new TypeError("Symbol.asyncIterator is not defined.");
	var m = o[Symbol.asyncIterator], i;
	return m ? m.call(o) : (o = typeof __values === "function" ? __values(o) : o[Symbol.iterator](), i = {}, verb("next"), verb("throw"), verb("return"), i[Symbol.asyncIterator] = function() {
		return this;
	}, i);
	function verb(n) {
		i[n] = o[n] && function(v) {
			return new Promise(function(resolve, reject) {
				v = o[n](v), settle(resolve, reject, v.done, v.value);
			});
		};
	}
	function settle(resolve, reject, d, v) {
		Promise.resolve(v).then(function(v) {
			resolve({
				value: v,
				done: d
			});
		}, reject);
	}
};
var __await$2 = function(v) {
	return this instanceof __await$2 ? (this.v = v, this) : new __await$2(v);
};
var __asyncGenerator$2 = function(thisArg, _arguments, generator) {
	if (!Symbol.asyncIterator) throw new TypeError("Symbol.asyncIterator is not defined.");
	var g = generator.apply(thisArg, _arguments || []), i, q = [];
	return i = Object.create((typeof AsyncIterator === "function" ? AsyncIterator : Object).prototype), verb("next"), verb("throw"), verb("return", awaitReturn), i[Symbol.asyncIterator] = function() {
		return this;
	}, i;
	function awaitReturn(f) {
		return function(v) {
			return Promise.resolve(v).then(f, reject);
		};
	}
	function verb(n, f) {
		if (g[n]) {
			i[n] = function(v) {
				return new Promise(function(a, b) {
					q.push([
						n,
						v,
						a,
						b
					]) > 1 || resume(n, v);
				});
			};
			if (f) i[n] = f(i[n]);
		}
	}
	function resume(n, v) {
		try {
			step(g[n](v));
		} catch (e) {
			settle(q[0][3], e);
		}
	}
	function step(r) {
		r.value instanceof __await$2 ? Promise.resolve(r.value.v).then(fulfill, reject) : settle(q[0][2], r);
	}
	function fulfill(value) {
		resume("next", value);
	}
	function reject(value) {
		resume("throw", value);
	}
	function settle(f, v) {
		if (f(v), q.shift(), q.length) resume(q[0][0], q[0][1]);
	}
};
var __asyncDelegator$1 = function(o) {
	var i = {}, p;
	return verb("next"), verb("throw", function(e) {
		throw e;
	}), verb("return"), i[Symbol.iterator] = function() {
		return this;
	}, i;
	function verb(n, f) {
		i[n] = o[n] ? function(v) {
			return (p = !p) ? {
				value: __await$2(o[n](v)),
				done: false
			} : f ? f(v) : v;
		} : f;
	}
};
/**
* Create an asynchronous iterable from an array.
*
* @private Internal code, does not follow semantic versioning.
*/
function createAsyncIterable(items) {
	return __asyncGenerator$2(this, arguments, function* createAsyncIterable_1() {
		yield __await$2(yield* __asyncDelegator$1(__asyncValues$1(items)));
	});
}
// node_modules/@connectrpc/connect/dist/esm/promise-client.js
var __asyncValues = function(o) {
	if (!Symbol.asyncIterator) throw new TypeError("Symbol.asyncIterator is not defined.");
	var m = o[Symbol.asyncIterator], i;
	return m ? m.call(o) : (o = typeof __values === "function" ? __values(o) : o[Symbol.iterator](), i = {}, verb("next"), verb("throw"), verb("return"), i[Symbol.asyncIterator] = function() {
		return this;
	}, i);
	function verb(n) {
		i[n] = o[n] && function(v) {
			return new Promise(function(resolve, reject) {
				v = o[n](v), settle(resolve, reject, v.done, v.value);
			});
		};
	}
	function settle(resolve, reject, d, v) {
		Promise.resolve(v).then(function(v) {
			resolve({
				value: v,
				done: d
			});
		}, reject);
	}
};
var __await$1 = function(v) {
	return this instanceof __await$1 ? (this.v = v, this) : new __await$1(v);
};
var __asyncDelegator = function(o) {
	var i = {}, p;
	return verb("next"), verb("throw", function(e) {
		throw e;
	}), verb("return"), i[Symbol.iterator] = function() {
		return this;
	}, i;
	function verb(n, f) {
		i[n] = o[n] ? function(v) {
			return (p = !p) ? {
				value: __await$1(o[n](v)),
				done: false
			} : f ? f(v) : v;
		} : f;
	}
};
var __asyncGenerator$1 = function(thisArg, _arguments, generator) {
	if (!Symbol.asyncIterator) throw new TypeError("Symbol.asyncIterator is not defined.");
	var g = generator.apply(thisArg, _arguments || []), i, q = [];
	return i = Object.create((typeof AsyncIterator === "function" ? AsyncIterator : Object).prototype), verb("next"), verb("throw"), verb("return", awaitReturn), i[Symbol.asyncIterator] = function() {
		return this;
	}, i;
	function awaitReturn(f) {
		return function(v) {
			return Promise.resolve(v).then(f, reject);
		};
	}
	function verb(n, f) {
		if (g[n]) {
			i[n] = function(v) {
				return new Promise(function(a, b) {
					q.push([
						n,
						v,
						a,
						b
					]) > 1 || resume(n, v);
				});
			};
			if (f) i[n] = f(i[n]);
		}
	}
	function resume(n, v) {
		try {
			step(g[n](v));
		} catch (e) {
			settle(q[0][3], e);
		}
	}
	function step(r) {
		r.value instanceof __await$1 ? Promise.resolve(r.value.v).then(fulfill, reject) : settle(q[0][2], r);
	}
	function fulfill(value) {
		resume("next", value);
	}
	function reject(value) {
		resume("throw", value);
	}
	function settle(f, v) {
		if (f(v), q.shift(), q.length) resume(q[0][0], q[0][1]);
	}
};
/**
* Create a Client for the given service, invoking RPCs through the
* given transport.
*/
function createClient(service, transport) {
	return makeAnyClient(service, (method) => {
		switch (method.methodKind) {
			case "unary": return createUnaryFn(transport, method);
			case "server_streaming": return createServerStreamingFn(transport, method);
			case "client_streaming": return createClientStreamingFn(transport, method);
			case "bidi_streaming": return createBiDiStreamingFn(transport, method);
			default: return null;
		}
	});
}
function createUnaryFn(transport, method) {
	return async (input, options) => {
		var _a, _b;
		const response = await transport.unary(method, options === null || options === void 0 ? void 0 : options.signal, options === null || options === void 0 ? void 0 : options.timeoutMs, options === null || options === void 0 ? void 0 : options.headers, input, options === null || options === void 0 ? void 0 : options.contextValues);
		(_a = options === null || options === void 0 ? void 0 : options.onHeader) === null || _a === void 0 || _a.call(options, response.header);
		(_b = options === null || options === void 0 ? void 0 : options.onTrailer) === null || _b === void 0 || _b.call(options, response.trailer);
		return response.message;
	};
}
function createServerStreamingFn(transport, method) {
	return (input, options) => handleStreamResponse(transport.stream(method, options === null || options === void 0 ? void 0 : options.signal, options === null || options === void 0 ? void 0 : options.timeoutMs, options === null || options === void 0 ? void 0 : options.headers, createAsyncIterable([input]), options === null || options === void 0 ? void 0 : options.contextValues), options);
}
function createClientStreamingFn(transport, method) {
	return async (request, options) => {
		var _a, e_1, _b, _c;
		var _d, _e;
		const response = await transport.stream(method, options === null || options === void 0 ? void 0 : options.signal, options === null || options === void 0 ? void 0 : options.timeoutMs, options === null || options === void 0 ? void 0 : options.headers, request, options === null || options === void 0 ? void 0 : options.contextValues);
		(_d = options === null || options === void 0 ? void 0 : options.onHeader) === null || _d === void 0 || _d.call(options, response.header);
		let singleMessage;
		let count = 0;
		try {
			for (var _f = true, _g = __asyncValues(response.message), _h; _h = await _g.next(), _a = _h.done, !_a; _f = true) {
				_c = _h.value;
				_f = false;
				singleMessage = _c;
				count++;
			}
		} catch (e_1_1) {
			e_1 = { error: e_1_1 };
		} finally {
			try {
				if (!_f && !_a && (_b = _g.return)) await _b.call(_g);
			} finally {
				if (e_1) throw e_1.error;
			}
		}
		if (!singleMessage) throw new ConnectError("protocol error: missing response message", Code.Unimplemented);
		if (count > 1) throw new ConnectError("protocol error: received extra messages for client streaming method", Code.Unimplemented);
		(_e = options === null || options === void 0 ? void 0 : options.onTrailer) === null || _e === void 0 || _e.call(options, response.trailer);
		return singleMessage;
	};
}
function createBiDiStreamingFn(transport, method) {
	return (request, options) => handleStreamResponse(transport.stream(method, options === null || options === void 0 ? void 0 : options.signal, options === null || options === void 0 ? void 0 : options.timeoutMs, options === null || options === void 0 ? void 0 : options.headers, request, options === null || options === void 0 ? void 0 : options.contextValues), options);
}
function handleStreamResponse(stream, options) {
	const it = (function() {
		return __asyncGenerator$1(this, arguments, function* () {
			var _a, _b;
			const response = yield __await$1(stream);
			(_a = options === null || options === void 0 ? void 0 : options.onHeader) === null || _a === void 0 || _a.call(options, response.header);
			yield __await$1(yield* __asyncDelegator(__asyncValues(response.message)));
			(_b = options === null || options === void 0 ? void 0 : options.onTrailer) === null || _b === void 0 || _b.call(options, response.trailer);
		});
	})()[Symbol.asyncIterator]();
	return { [Symbol.asyncIterator]: () => ({ next: () => it.next() }) };
}
// node_modules/@connectrpc/connect/dist/esm/protocol/signals.js
/**
* Create an AbortController that is automatically aborted if one of the given
* signals is aborted.
*
* For convenience, the linked AbortSignals can be undefined.
*
* If the controller or any of the signals is aborted, all event listeners are
* removed.
*
* @private Internal code, does not follow semantic versioning.
*/
function createLinkedAbortController(...signals) {
	const controller = new AbortController();
	const sa = signals.filter((s) => s !== void 0).concat(controller.signal);
	for (const signal of sa) {
		if (signal.aborted) {
			onAbort.apply(signal);
			break;
		}
		signal.addEventListener("abort", onAbort);
	}
	function onAbort() {
		if (!controller.signal.aborted) controller.abort(getAbortSignalReason(this));
		for (const signal of sa) signal.removeEventListener("abort", onAbort);
	}
	return controller;
}
/**
* Create a deadline signal. The returned object contains an AbortSignal, but
* also a cleanup function to stop the timer, which must be called once the
* calling code is no longer interested in the signal.
*
* Ideally, we would simply use AbortSignal.timeout(), but it is not widely
* available yet.
*
* @private Internal code, does not follow semantic versioning.
*/
function createDeadlineSignal(timeoutMs) {
	const controller = new AbortController();
	const listener = () => {
		controller.abort(new ConnectError("the operation timed out", Code.DeadlineExceeded));
	};
	let timeoutId;
	if (timeoutMs !== void 0) {
		if (timeoutMs <= 0) listener();
		else timeoutId = setTimeout(listener, timeoutMs);
	}
	return {
		signal: controller.signal,
		cleanup: () => clearTimeout(timeoutId)
	};
}
/**
* Returns the reason why an AbortSignal was aborted. Returns undefined if the
* signal has not been aborted.
*
* The property AbortSignal.reason is not widely available. This function
* returns an AbortError if the signal is aborted, but reason is undefined.
*
* @private Internal code, does not follow semantic versioning.
*/
function getAbortSignalReason(signal) {
	if (!signal.aborted) return;
	if (signal.reason !== void 0) return signal.reason;
	const e = /* @__PURE__ */ new Error("This operation was aborted");
	e.name = "AbortError";
	return e;
}
// node_modules/@connectrpc/connect/dist/esm/context-values.js
/**
* createContextValues creates a new ContextValues.
*/
function createContextValues() {
	return {
		get(key) {
			return key.id in this ? this[key.id] : key.defaultValue;
		},
		set(key, value) {
			this[key.id] = value;
			return this;
		},
		delete(key) {
			delete this[key.id];
			return this;
		}
	};
}
// node_modules/@connectrpc/connect/dist/esm/protocol-grpc-web/trailer.js
/**
* Parse a gRPC-web trailer, a set of header fields separated by CRLF.
*
* @private Internal code, does not follow semantic versioning.
*/
function trailerParse(data) {
	const headers = new Headers();
	const lines = new TextDecoder().decode(data).split("\r\n");
	for (const line of lines) {
		if (line === "") continue;
		const i = line.indexOf(":");
		if (i > 0) {
			const name = line.substring(0, i).trim();
			const value = line.substring(i + 1).trim();
			headers.append(name, value);
		}
	}
	return headers;
}
// node_modules/@connectrpc/connect/dist/esm/protocol-grpc/headers.js
/**
* @private Internal code, does not follow semantic versioning.
*/
var headerContentType = "Content-Type";
var headerTimeout = "Grpc-Timeout";
var headerGrpcStatus = "Grpc-Status";
var headerStatusDetailsBin = "Grpc-Status-Details-Bin";
var headerUserAgent = "User-Agent";
// node_modules/@connectrpc/connect/dist/esm/protocol-grpc-web/headers.js
/**
* gRPC-web does not use the standard header User-Agent.
*
* @private Internal code, does not follow semantic versioning.
*/
var headerXUserAgent = "X-User-Agent";
/**
* The canonical grpc/grpc-web JavaScript implementation sets
* this request header with value "1".
* Some servers may rely on the header to identify gRPC-web
* requests. For example the proxy by improbable:
* https://github.com/improbable-eng/grpc-web/blob/53aaf4cdc0fede7103c1b06f0cfc560c003a5c41/go/grpcweb/wrapper.go#L231
*
* @private Internal code, does not follow semantic versioning.
*/
var headerXGrpcWeb = "X-Grpc-Web";
// node_modules/@connectrpc/connect/dist/esm/protocol-grpc-web/content-type.js
var contentTypeProto = "application/grpc-web+proto";
var contentTypeJson = "application/grpc-web+json";
// node_modules/@bufbuild/protobuf/dist/esm/codegenv2/service.js
/**
* Hydrate a service descriptor.
*
* @private
*/
function serviceDesc(file, path, ...paths) {
	if (paths.length > 0) throw new Error();
	return file.services[path];
}
/**
* Describes the message google.rpc.Status.
* Use `create(StatusSchema)` to create a new message.
*/
var StatusSchema = /*@__PURE__*/ messageDesc(/* @__PURE__ */ fileDesc("CgxzdGF0dXMucHJvdG8SCmdvb2dsZS5ycGMiTgoGU3RhdHVzEgwKBGNvZGUYASABKAUSDwoHbWVzc2FnZRgCIAEoCRIlCgdkZXRhaWxzGAMgAygLMhQuZ29vZ2xlLnByb3RvYnVmLkFueUJeCg5jb20uZ29vZ2xlLnJwY0ILU3RhdHVzUHJvdG9QAVo3Z29vZ2xlLmdvbGFuZy5vcmcvZ2VucHJvdG8vZ29vZ2xlYXBpcy9ycGMvc3RhdHVzO3N0YXR1c6ICA1JQQ2IGcHJvdG8z", [file_google_protobuf_any]), 0);
/**
* Find an error status in the given Headers object, which can be either
* a trailer, or a header (as allowed for so-called trailers-only responses).
* The field "grpc-status-details-bin" is inspected, and if not present,
* the fields "grpc-status" and "grpc-message" are used.
* Returns an error only if the gRPC status code is > 0.
*
* @private Internal code, does not follow semantic versioning.
*/
function findTrailerError(headerOrTrailer) {
	var _a;
	const statusBytes = headerOrTrailer.get(headerStatusDetailsBin);
	if (statusBytes != null) {
		const status = decodeBinaryHeader(statusBytes, StatusSchema);
		if (status.code == 0) return;
		const error = new ConnectError(status.message, status.code, headerOrTrailer);
		error.details = status.details.map((any) => ({
			type: any.typeUrl.substring(any.typeUrl.lastIndexOf("/") + 1),
			value: any.value
		}));
		error.isWireError = true;
		return error;
	}
	const grpcStatus = headerOrTrailer.get(headerGrpcStatus);
	if (grpcStatus != null) {
		if (grpcStatus === "0") return;
		const code = parseInt(grpcStatus, 10);
		let error;
		if (code in Code) error = new ConnectError(decodeURIComponent((_a = headerOrTrailer.get("Grpc-Message")) !== null && _a !== void 0 ? _a : ""), code, headerOrTrailer);
		else error = new ConnectError(`invalid grpc-status: ${grpcStatus}`, Code.Internal, headerOrTrailer);
		error.isWireError = true;
		return error;
	}
}
// node_modules/@connectrpc/connect/dist/esm/protocol/create-method-url.js
/**
* Create a URL for the given RPC. This simply adds the qualified
* service name, a slash, and the method name to the path of the given
* baseUrl.
*
* For example, the baseUri https://example.com and method "Say" from
* the service example.ElizaService results in:
* https://example.com/example.ElizaService/Say
*
* This format is used by the protocols Connect, gRPC and Twirp.
*
* Note that this function also accepts a protocol-relative baseUrl.
* If given an empty string or "/" as a baseUrl, it returns just the
* path.
*/
function createMethodUrl(baseUrl, method) {
	return baseUrl.toString().replace(/\/?$/, `/${method.parent.typeName}/${method.name}`);
}
// node_modules/@connectrpc/connect/dist/esm/protocol/normalize.js
/**
*  Takes a partial protobuf messages of the
*  specified message type as input, and returns full instances.
*/
function normalize(desc, message) {
	return create(desc, message);
}
/**
* Takes an AsyncIterable of partial protobuf messages of the
* specified message type as input, and yields full instances.
*/
function normalizeIterable(desc, input) {
	function transform(result) {
		if (result.done === true) return result;
		return {
			done: result.done,
			value: normalize(desc, result.value)
		};
	}
	return { [Symbol.asyncIterator]() {
		const it = input[Symbol.asyncIterator]();
		const res = { next: () => it.next().then(transform) };
		if (it.throw !== void 0) res.throw = (e) => it.throw(e).then(transform);
		if (it.return !== void 0) res.return = (v) => it.return(v).then(transform);
		return res;
	} };
}
// node_modules/@connectrpc/connect/dist/esm/interceptor.js
/**
* applyInterceptors takes the given UnaryFn or ServerStreamingFn, and wraps
* it with each of the given interceptors, returning a new UnaryFn or
* ServerStreamingFn.
*/
function applyInterceptors(next, interceptors) {
	if (!interceptors) return next;
	for (const i of interceptors.concat().reverse()) next = i(next);
	return next;
}
// node_modules/@connectrpc/connect/dist/esm/protocol/serialization.js
/**
* Sets default JSON serialization options for connect-es.
*
* With standard protobuf JSON serialization, unknown JSON fields are
* rejected by default. In connect-es, unknown JSON fields are ignored
* by default.
*/
function getJsonOptions(options) {
	var _a;
	const o = Object.assign({}, options);
	(_a = o.ignoreUnknownFields) !== null && _a !== void 0 || (o.ignoreUnknownFields = true);
	return o;
}
/**
* Returns functions to normalize and serialize the input message
* of an RPC, and to parse the output message of an RPC.
*
* @private Internal code, does not follow semantic versioning.
*/
function createClientMethodSerializers(method, useBinaryFormat, jsonOptions, binaryOptions) {
	const input = useBinaryFormat ? createBinarySerialization(method.input, binaryOptions) : createJsonSerialization(method.input, jsonOptions);
	return {
		parse: (useBinaryFormat ? createBinarySerialization(method.output, binaryOptions) : createJsonSerialization(method.output, jsonOptions)).parse,
		serialize: input.serialize
	};
}
/**
* Creates a Serialization object for serializing the given protobuf message
* with the protobuf binary format.
*/
function createBinarySerialization(desc, options) {
	return {
		parse(data) {
			try {
				return fromBinary(desc, data, options);
			} catch (e) {
				throw new ConnectError(`parse binary: ${e instanceof Error ? e.message : String(e)}`, Code.Internal);
			}
		},
		serialize(data) {
			try {
				return toBinary(desc, data, options);
			} catch (e) {
				throw new ConnectError(`serialize binary: ${e instanceof Error ? e.message : String(e)}`, Code.Internal);
			}
		}
	};
}
/**
* Creates a Serialization object for serializing the given protobuf message
* with the protobuf canonical JSON encoding.
*
* By default, unknown fields are ignored.
*/
function createJsonSerialization(desc, options) {
	var _a, _b;
	const textEncoder = (_a = options === null || options === void 0 ? void 0 : options.textEncoder) !== null && _a !== void 0 ? _a : new TextEncoder();
	const textDecoder = (_b = options === null || options === void 0 ? void 0 : options.textDecoder) !== null && _b !== void 0 ? _b : new TextDecoder();
	const o = getJsonOptions(options);
	return {
		parse(data) {
			try {
				return fromJsonString(desc, textDecoder.decode(data), o);
			} catch (e) {
				throw ConnectError.from(e, Code.InvalidArgument);
			}
		},
		serialize(data) {
			try {
				const json = toJsonString(desc, data, o);
				return textEncoder.encode(json);
			} catch (e) {
				throw ConnectError.from(e, Code.Internal);
			}
		}
	};
}
// node_modules/@connectrpc/connect/dist/esm/protocol/run-call.js
/**
* Runs a unary method with the given interceptors. Note that this function
* is only used when implementing a Transport.
*/
function runUnaryCall(opt) {
	const next = applyInterceptors(opt.next, opt.interceptors);
	const [signal, abort, done] = setupSignal(opt);
	return next(Object.assign(Object.assign({}, opt.req), {
		message: normalize(opt.req.method.input, opt.req.message),
		signal
	})).then((res) => {
		done();
		return res;
	}, abort);
}
/**
* Runs a server-streaming method with the given interceptors. Note that this
* function is only used when implementing a Transport.
*/
function runStreamingCall(opt) {
	const next = applyInterceptors(opt.next, opt.interceptors);
	const [signal, abort, done] = setupSignal(opt);
	const req = Object.assign(Object.assign({}, opt.req), {
		message: normalizeIterable(opt.req.method.input, opt.req.message),
		signal
	});
	let doneCalled = false;
	signal.addEventListener("abort", function() {
		var _a, _b;
		const it = opt.req.message[Symbol.asyncIterator]();
		if (!doneCalled) (_a = it.throw) === null || _a === void 0 || _a.call(it, this.reason).catch(() => {});
		(_b = it.return) === null || _b === void 0 || _b.call(it).catch(() => {});
	});
	return next(req).then((res) => {
		return Object.assign(Object.assign({}, res), { message: { [Symbol.asyncIterator]() {
			const it = res.message[Symbol.asyncIterator]();
			return { next() {
				if (!doneCalled && signal.aborted) return abort(getAbortSignalReason(signal));
				return it.next().then((r) => {
					if (r.done == true) {
						doneCalled = true;
						done();
					}
					return r;
				}, abort);
			} };
		} } });
	}, abort);
}
/**
* Create an AbortSignal for Transport implementations. The signal is available
* in UnaryRequest and StreamingRequest, and is triggered when the call is
* aborted (via a timeout or explicit cancellation), errored (e.g. when reading
* an error from the server from the wire), or finished successfully.
*
* Transport implementations can pass the signal to HTTP clients to ensure that
* there are no unused connections leak.
*
* Returns a tuple:
* [0]: The signal, which is also aborted if the optional deadline is reached.
* [1]: Function to call if the Transport encountered an error.
* [2]: Function to call if the Transport finished without an error.
*/
function setupSignal(opt) {
	const { signal, cleanup } = createDeadlineSignal(opt.timeoutMs);
	const controller = createLinkedAbortController(opt.signal, signal);
	return [
		controller.signal,
		function abort(reason) {
			const e = controller.signal.aborted ? ConnectError.from(getAbortSignalReason(controller.signal), Code.Canceled) : ConnectError.from(reason);
			controller.abort(e);
			cleanup();
			return Promise.reject(e);
		},
		function done() {
			cleanup();
			controller.abort();
		}
	];
}
// node_modules/svelterust/src/runtime/app/paths.js
var base = "";
/** @param {{ base: string, assets: string }} paths */
function set_paths(paths) {
	base = paths.base;
	paths.assets;
}
function href(screen, id, query = {}) {
	const params = new URLSearchParams(Object.entries(query).filter(([, v]) => v !== "" && v !== "all"));
	return `${base}/${screen}${id === void 0 ? "" : `/${encodeURIComponent(String(id))}`}${params.size ? `?${params}` : ""}`;
}
// src/format.ts
var dateFields = {
	year: "numeric",
	month: "short",
	day: "numeric",
	hour: "2-digit",
	minute: "2-digit",
	second: "2-digit",
	timeZoneName: "short"
};
var dateFormat = new Intl.DateTimeFormat("en-US", dateFields);
var diagnosticDateFormat = new Intl.DateTimeFormat("en-US", {
	...dateFields,
	fractionalSecondDigits: 3
});
var timestamp = (value, diagnostic = false) => value ? (diagnostic ? diagnosticDateFormat : dateFormat).format(new Date(Number(value))) : "Not recorded";
var label = (value) => value.toLowerCase().replaceAll("_", " ").replace(/^\w/, (c) => c.toUpperCase());
function phoneLabel(phone, subscribers) {
	const subscriber = subscribers.find((s) => s.id === phone.subscriberId);
	return [phone.subscriberName || subscriber?.name, phone.subscriberPhoneNumber || subscriber?.phoneNumber].filter(Boolean).join(" · ") || phone.identity || `Phone ${phone.id}`;
}
// src/gen/operations_pb.ts
/**
* Describes the file operations.proto.
*/
var file_operations = /*@__PURE__*/ fileDesc("ChBvcGVyYXRpb25zLnByb3RvEhJpZGVuLm9wZXJhdGlvbnMudjEiOgoVTGlzdGVuRGlzcGF0Y2hSZXF1ZXN0Eg8KB25ldHdvcmsYASABKAkSEAoIZ3JvdXBfaWQYAiABKA0ifwoSRGlzcGF0Y2hBdWRpb0NodW5rEhYKDnNhbXBsZV9yYXRlX2h6GAEgASgNEhEKCXBjbV9zMTZsZRgCIAEoDBIRCgl0YWxrZXJfaWQYAyABKA0SEwoLZGlzcGF0Y2hfaWQYBCABKAMSFgoOZHJvcHBlZF9jaHVua3MYBSABKAQiUAoURGlzcGF0Y2hBdWRpb1JlcXVlc3QSEwoLZGlzcGF0Y2hfaWQYASABKAMSEAoIc2VxdWVuY2UYAiABKAQSEQoJcGNtX3MxNmxlGAMgASgMInUKFFN0YXJ0RGlzcGF0Y2hSZXF1ZXN0Eg8KB25ldHdvcmsYASABKAkSEAoIZ3JvdXBfaWQYAiABKA0SEQoJdGFsa2VyX2lkGAMgASgNEhMKC2R1cmF0aW9uX21zGAQgASgNEhIKCnJlcXVlc3RfaWQYBSABKAkiqwMKDERpc3BhdGNoQ2FsbBIKCgJpZBgBIAEoAxIPCgduZXR3b3JrGAIgASgJEhAKCGdyb3VwX2lkGAMgASgNEhEKCXRhbGtlcl9pZBgEIAEoDRITCgtkdXJhdGlvbl9tcxgFIAEoDRIwCgVzdGF0ZRgGIAEoDjIhLmlkZW4ub3BlcmF0aW9ucy52MS5EaXNwYXRjaFN0YXRlEg4KBmRldGFpbBgHIAEoCRIXCg9jcmVhdGVkX3VuaXhfbXMYCCABKAMSFwoPdXBkYXRlZF91bml4X21zGAkgASgDEh4KFmNhbmNlbGxhdGlvbl9yZXF1ZXN0ZWQYCiABKAgSHwoSY2hhbm5lbF9pZGVudGlmaWVyGAsgASgNSACIAQESJQoYcmVzcG9uZGluZ19pbmRpdmlkdWFsX2lkGAwgASgNSAGIAQESHgoRY3VycmVudF90YWxrZXJfaWQYDSABKA1IAogBAUIVChNfY2hhbm5lbF9pZGVudGlmaWVyQhsKGV9yZXNwb25kaW5nX2luZGl2aWR1YWxfaWRCFAoSX2N1cnJlbnRfdGFsa2VyX2lkIkMKEERpc3BhdGNoQ2FsbExpc3QSLwoFY2FsbHMYASADKAsyIC5pZGVuLm9wZXJhdGlvbnMudjEuRGlzcGF0Y2hDYWxsIgcKBUVtcHR5IhYKCFJlY29yZElkEgoKAmlkGAEgASgDIoIBCgZNZXRyaWMSDAoEbmFtZRgBIAEoCRITCgZudW1iZXIYAiABKAFIAIgBARIMCgR0ZXh0GAMgASgJEgwKBHVuaXQYBCABKAkSGgoSdW5hdmFpbGFibGVfcmVhc29uGAUgASgJEhIKCnByb3ZlbmFuY2UYBiABKAlCCQoHX251bWJlciKKAgoKU3Vic2NyaWJlchIKCgJpZBgBIAEoAxIMCgRuYW1lGAIgASgJEjcKDWlkZW50aXR5X2tpbmQYAyABKA4yIC5pZGVuLm9wZXJhdGlvbnMudjEuSWRlbnRpdHlLaW5kEhAKCGlkZW50aXR5GAQgASgJEg8KB2VuYWJsZWQYBSABKAgSDQoFbm90ZXMYBiABKAkSEAoIcmV2aXNpb24YByABKAQSFwoPY3JlYXRlZF91bml4X21zGAggASgDEhcKD3VwZGF0ZWRfdW5peF9tcxgJIAEoAxIPCgdkZWxldGVkGAogASgIEhQKDHBob25lX251bWJlchgLIAEoCRIMCgRpbXNpGAwgASgJIscBCg9TdWJzY3JpYmVyV3JpdGUSCgoCaWQYASABKAMSDAoEbmFtZRgCIAEoCRI3Cg1pZGVudGl0eV9raW5kGAMgASgOMiAuaWRlbi5vcGVyYXRpb25zLnYxLklkZW50aXR5S2luZBIQCghpZGVudGl0eRgEIAEoCRIPCgdlbmFibGVkGAUgASgIEg0KBW5vdGVzGAYgASgJEhkKEWV4cGVjdGVkX3JldmlzaW9uGAcgASgEEhQKDHBob25lX251bWJlchgIIAEoCSJ4Cg5EaXJlY3RvcnlRdWVyeRINCgVsaW1pdBgBIAEoDRIOCgZvZmZzZXQYAiABKA0SDAoEdGV4dBgDIAEoCRI5Cg5waG9uZV9hY3Rpdml0eRgEIAEoDjIhLmlkZW4ub3BlcmF0aW9ucy52MS5QaG9uZUFjdGl2aXR5IoYBCg5TdWJzY3JpYmVyTGlzdBIzCgtzdWJzY3JpYmVycxgBIAMoCzIeLmlkZW4ub3BlcmF0aW9ucy52MS5TdWJzY3JpYmVyEhgKC25leHRfb2Zmc2V0GAIgASgNSACIAQESFQoNdG90YWxfbWF0Y2hlcxgDIAEoBEIOCgxfbmV4dF9vZmZzZXQiQAoXRGVsZXRlU3Vic2NyaWJlclJlcXVlc3QSCgoCaWQYASABKAMSGQoRZXhwZWN0ZWRfcmV2aXNpb24YAiABKAQikQMKBVBob25lEgoKAmlkGAEgASgDEg4KBnJ1bl9pZBgCIAEoCRISCgpzZXNzaW9uX2lkGAMgASgJEhAKCGlkZW50aXR5GAQgASgJEjcKDWlkZW50aXR5X2tpbmQYBSABKA4yIC5pZGVuLm9wZXJhdGlvbnMudjEuSWRlbnRpdHlLaW5kEhoKDXN1YnNjcmliZXJfaWQYBiABKANIAIgBARIcChRhc3NvY2lhdGlvbl9ldmlkZW5jZRgHIAEoCRIVCg1maXJzdF91bml4X21zGAggASgDEhQKDGxhc3RfdW5peF9tcxgJIAEoAxIQCghtZXNzYWdlcxgKIAEoBBIPCgdjaGFubmVsGAsgASgJEhoKEnN1YnNjcmliZXJfZGVsZXRlZBgMIAEoCBIXCg9zdWJzY3JpYmVyX25hbWUYDSABKAkSDQoFaW1laXMYDiADKAkSDAoEaW1zaRgPIAEoCRIfChdzdWJzY3JpYmVyX3Bob25lX251bWJlchgQIAEoCUIQCg5fc3Vic2NyaWJlcl9pZCJ3CglQaG9uZUxpc3QSKQoGcGhvbmVzGAEgAygLMhkuaWRlbi5vcGVyYXRpb25zLnYxLlBob25lEhgKC25leHRfb2Zmc2V0GAIgASgNSACIAQESFQoNdG90YWxfbWF0Y2hlcxgDIAEoBEIOCgxfbmV4dF9vZmZzZXQiUgoQTGlua1Bob25lUmVxdWVzdBIQCghwaG9uZV9pZBgBIAEoAxIaCg1zdWJzY3JpYmVyX2lkGAIgASgDSACIAQFCEAoOX3N1YnNjcmliZXJfaWQigwYKCUwzTWVzc2FnZRIKCgJpZBgBIAEoAxIOCgZydW5faWQYAiABKAkSEgoKc2Vzc2lvbl9pZBgDIAEoCRIPCgd1bml4X21zGAQgASgDEhAKCHNlcXVlbmNlGAUgASgEEhMKC3Nsb3RfbnVtYmVyGAYgASgNEhkKDHNhbXBsZV9pbmRleBgHIAEoBEgAiAEBEjAKCWRpcmVjdGlvbhgIIAEoDjIdLmlkZW4ub3BlcmF0aW9ucy52MS5EaXJlY3Rpb24SDwoHY2hhbm5lbBgJIAEoCRIwCglpbnRlZ3JpdHkYCiABKA4yHS5pZGVuLm9wZXJhdGlvbnMudjEuSW50ZWdyaXR5EjcKDWRlY29kZV9zdGF0dXMYCyABKA4yIC5pZGVuLm9wZXJhdGlvbnMudjEuRGVjb2RlU3RhdHVzEgwKBG5hbWUYDCABKAkSIwoWcHJvdG9jb2xfZGlzY3JpbWluYXRvchgNIAEoDUgBiAEBEhkKDG1lc3NhZ2VfdHlwZRgOIAEoDUgCiAEBEhsKDnRyYW5zYWN0aW9uX2lkGA8gASgNSAOIAQESDwoHcmF3X3BkdRgQIAEoDBIoCgdkZWNvZGVkGBEgASgLMhcuZ29vZ2xlLnByb3RvYnVmLlN0cnVjdBITCgtwYXJzZV9lcnJvchgSIAEoCRIVCghwaG9uZV9pZBgTIAEoA0gEiAEBEhEKCXVuZGVjb2RlZBgUIAMoCRISCgpwcm92ZW5hbmNlGBUgASgJEhEKBHNhcGkYFiABKA1IBYgBARI8ChJzZW50X2lkZW50aXR5X2tpbmQYFyABKA4yIC5pZGVuLm9wZXJhdGlvbnMudjEuSWRlbnRpdHlLaW5kEhUKDXNlbnRfaWRlbnRpdHkYGCABKAlCDwoNX3NhbXBsZV9pbmRleEIZChdfcHJvdG9jb2xfZGlzY3JpbWluYXRvckIPCg1fbWVzc2FnZV90eXBlQhEKD190cmFuc2FjdGlvbl9pZEILCglfcGhvbmVfaWRCBwoFX3NhcGki4AQKDE1lc3NhZ2VRdWVyeRIWCgliZWZvcmVfaWQYASABKANIAIgBARINCgVsaW1pdBgCIAEoDRIVCghwaG9uZV9pZBgDIAEoA0gBiAEBEjUKCWRpcmVjdGlvbhgEIAEoDjIdLmlkZW4ub3BlcmF0aW9ucy52MS5EaXJlY3Rpb25IAogBARI8Cg1kZWNvZGVfc3RhdHVzGAUgASgOMiAuaWRlbi5vcGVyYXRpb25zLnYxLkRlY29kZVN0YXR1c0gDiAEBEgwKBHRleHQYBiABKAkSGQoRdW5hc3NvY2lhdGVkX29ubHkYByABKAgSEAoIcHJvdG9jb2wYCCABKAkSGgoNc2luY2VfdW5peF9tcxgJIAEoA0gEiAEBEhoKDXVudGlsX3VuaXhfbXMYCiABKANIBYgBARIOCgZydW5faWQYCyABKAkSEgoKc2Vzc2lvbl9pZBgMIAEoCRIPCgdjaGFubmVsGA0gASgJEhcKD2hpZGVfYnJvYWRjYXN0cxgOIAEoCBIVCghhZnRlcl9pZBgPIAEoA0gGiAEBEjMKC3JlY29yZF9raW5kGBAgASgOMh4uaWRlbi5vcGVyYXRpb25zLnYxLlJlY29yZEtpbmQSFgoJcmVjb3JkX2lkGBEgASgDSAeIAQFCDAoKX2JlZm9yZV9pZEILCglfcGhvbmVfaWRCDAoKX2RpcmVjdGlvbkIQCg5fZGVjb2RlX3N0YXR1c0IQCg5fc2luY2VfdW5peF9tc0IQCg5fdW50aWxfdW5peF9tc0ILCglfYWZ0ZXJfaWRCDAoKX3JlY29yZF9pZCKFAQoLTWVzc2FnZVBhZ2USLwoIbWVzc2FnZXMYASADKAsyHS5pZGVuLm9wZXJhdGlvbnMudjEuTDNNZXNzYWdlEhsKDm5leHRfYmVmb3JlX2lkGAIgASgDSACIAQESFQoNdG90YWxfbWF0Y2hlcxgDIAEoBEIRCg9fbmV4dF9iZWZvcmVfaWQi1AEKBUV2ZW50EgoKAmlkGAEgASgDEg4KBnJ1bl9pZBgCIAEoCRIPCgd1bml4X21zGAMgASgDEi0KBWxldmVsGAQgASgOMh4uaWRlbi5vcGVyYXRpb25zLnYxLkV2ZW50TGV2ZWwSEQoJY29tcG9uZW50GAUgASgJEg8KB21lc3NhZ2UYBiABKAkSFQoIcGhvbmVfaWQYByABKANIAIgBARInCgZmaWVsZHMYCCABKAsyFy5nb29nbGUucHJvdG9idWYuU3RydWN0QgsKCV9waG9uZV9pZCLrAgoKRXZlbnRRdWVyeRIWCgliZWZvcmVfaWQYASABKANIAIgBARINCgVsaW1pdBgCIAEoDRIMCgR0ZXh0GAMgASgJEjIKBWxldmVsGAQgASgOMh4uaWRlbi5vcGVyYXRpb25zLnYxLkV2ZW50TGV2ZWxIAYgBARIRCgljb21wb25lbnQYBSABKAkSDgoGcnVuX2lkGAYgASgJEhoKDXNpbmNlX3VuaXhfbXMYByABKANIAogBARIaCg11bnRpbF91bml4X21zGAggASgDSAOIAQESFQoNbWluaW11bV9sZXZlbBgJIAEoCBIVCghhZnRlcl9pZBgKIAEoA0gEiAEBEhUKCHBob25lX2lkGAsgASgDSAWIAQFCDAoKX2JlZm9yZV9pZEIICgZfbGV2ZWxCEAoOX3NpbmNlX3VuaXhfbXNCEAoOX3VudGlsX3VuaXhfbXNCCwoJX2FmdGVyX2lkQgsKCV9waG9uZV9pZCJ9CglFdmVudFBhZ2USKQoGZXZlbnRzGAEgAygLMhkuaWRlbi5vcGVyYXRpb25zLnYxLkV2ZW50EhsKDm5leHRfYmVmb3JlX2lkGAIgASgDSACIAQESFQoNdG90YWxfbWF0Y2hlcxgDIAEoBEIRCg9fbmV4dF9iZWZvcmVfaWQiwwEKCkFzc2lnbm1lbnQSEgoKc2Vzc2lvbl9pZBgBIAEoCRIYChByYW5kb21fcmVmZXJlbmNlGAIgASgNEhoKEmNoYW5uZWxfaWRlbnRpZmllchgDIAEoDRISCgppbnRlcmxlYXZlGAQgASgNEg4KBm9mZnNldBgFIAEoDRIYChBhc3NpZ25lZF9hdF9zbG90GAYgASgEEhcKD2V4cGlyZXNfYXRfc2xvdBgHIAEoBBIUCgxzZXR1cF9yZWFzb24YCCABKAkikAIKB0NhcHR1cmUSCgoCaWQYASABKAMSDAoEcGF0aBgCIAEoCRIOCgZydW5faWQYAyABKAkSDwoHdW5peF9tcxgEIAEoAxIPCgdzYW1wbGVzGAUgASgEEhYKDnNhbXBsZV9yYXRlX2h6GAYgASgNEhsKE2NlbnRlcl9mcmVxdWVuY3lfaHoYByABKAQSDwoHdHJpZ2dlchgIIAEoCRISCgpzZXNzaW9uX2lkGAkgASgJEhUKDW1ldGFkYXRhX2pzb24YCiABKAwSHAoPZmlsZV9zaXplX2J5dGVzGAsgASgESACIAQESFgoOZmlsZV9hdmFpbGFibGUYDCABKAhCEgoQX2ZpbGVfc2l6ZV9ieXRlcyI8CgtDYXB0dXJlTGlzdBItCghjYXB0dXJlcxgBIAMoCzIbLmlkZW4ub3BlcmF0aW9ucy52MS5DYXB0dXJlItcECghTbmFwc2hvdBIOCgZydW5faWQYASABKAkSEAoIcmV2aXNpb24YAiABKAQSDwoHdW5peF9tcxgDIAEoAxIwCglsaWZlY3ljbGUYBCABKA4yHS5pZGVuLm9wZXJhdGlvbnMudjEuTGlmZWN5Y2xlEigKBGNlbGwYBSADKAsyGi5pZGVuLm9wZXJhdGlvbnMudjEuTWV0cmljEikKBXJhZGlvGAYgAygLMhouaWRlbi5vcGVyYXRpb25zLnYxLk1ldHJpYxIsCghjb3VudGVycxgHIAMoCzIaLmlkZW4ub3BlcmF0aW9ucy52MS5NZXRyaWMSMwoLYXNzaWdubWVudHMYCCADKAsyHi5pZGVuLm9wZXJhdGlvbnMudjEuQXNzaWdubWVudBIWCg5kcm9wcGVkX2V2ZW50cxgJIAEoBBITCgtzbG90X251bWJlchgKIAEoDRIVCg1zbG90c19lbGFwc2VkGAsgASgEEjAKDGNhcGFiaWxpdGllcxgMIAMoCzIaLmlkZW4ub3BlcmF0aW9ucy52MS5NZXRyaWMSGgoSY29uZmlndXJhdGlvbl95YW1sGA0gASgJEi4KCHNwZWN0cnVtGA8gASgLMhwuaWRlbi5vcGVyYXRpb25zLnYxLlNwZWN0cnVtEhcKD2xhc3RfcnhfdW5peF9tcxgQIAEoAxIbChNsYXN0X3VwbGlua191bml4X21zGBEgASgDEhgKEHJlY29yZHNfcmV2aXNpb24YEiABKARKBAgOEA9SFmNvbmZpZ3VyYXRpb25fcmV2aXNpb24iQwoOQ29udHJvbFJlcXVlc3QSMQoGYWN0aW9uGAEgASgOMiEuaWRlbi5vcGVyYXRpb25zLnYxLkNvbnRyb2xBY3Rpb24iIAoNQ29tbWFuZFJlc3VsdBIPCgdtZXNzYWdlGAEgASgJImgKCFNwZWN0cnVtEhEKCW9mZnNldF9oehgBIAMoAhIMCgRkYmZzGAIgAygCEhYKDnNhbXBsZV9yYXRlX2h6GAMgASgNEg8KB3VuaXhfbXMYBCABKAMSEgoKcHJvdmVuYW5jZRgFIAEoCSK2AwoMUmVnaXN0cmF0aW9uEgoKAmlkGAEgASgDEjcKDWlkZW50aXR5X2tpbmQYAiABKA4yIC5pZGVuLm9wZXJhdGlvbnMudjEuSWRlbnRpdHlLaW5kEhAKCGlkZW50aXR5GAMgASgJEg8KB25ldHdvcmsYBCABKAkSDAoEaW1zaRgFIAEoCRIMCgR0bXNpGAYgASgNEhUKDWluZGl2aWR1YWxfaWQYByABKA0SEQoJZ3JvdXBfaWRzGAggAygNEhoKDXN1YnNjcmliZXJfaWQYCSABKANIAIgBARI4CgdzZXJ2aWNlGAogASgOMicuaWRlbi5vcGVyYXRpb25zLnYxLlJlZ2lzdHJhdGlvblNlcnZpY2USNAoFc3RhdGUYCyABKA4yJS5pZGVuLm9wZXJhdGlvbnMudjEuUmVnaXN0cmF0aW9uU3RhdGUSDgoGcnVuX2lkGAwgASgJEhIKCnNlc3Npb25faWQYDSABKAkSDwoHdW5peF9tcxgOIAEoAxIOCgZkZXRhaWwYDyABKAkSFQoNYXV0aGVudGljYXRlZBgQIAEoCEIQCg5fc3Vic2NyaWJlcl9pZCJLChBSZWdpc3RyYXRpb25MaXN0EjcKDXJlZ2lzdHJhdGlvbnMYASADKAsyIC5pZGVuLm9wZXJhdGlvbnMudjEuUmVnaXN0cmF0aW9uIloKDlNlbmRTbXNSZXF1ZXN0EhYKDnJlY2lwaWVudF9pbXNpGAEgASgJEg4KBnNlbmRlchgCIAEoCRIMCgR0ZXh0GAMgASgJEhIKCnJlcXVlc3RfaWQYBCABKAki4AEKClNtc01lc3NhZ2USCgoCaWQYASABKAMSFgoOcmVjaXBpZW50X2ltc2kYAiABKAkSDgoGc2VuZGVyGAMgASgJEgwKBHRleHQYBCABKAkSKwoFc3RhdGUYBSABKA4yHC5pZGVuLm9wZXJhdGlvbnMudjEuU21zU3RhdGUSEAoIYXR0ZW1wdHMYBiABKA0SDgoGZGV0YWlsGAcgASgJEhcKD2NyZWF0ZWRfdW5peF9tcxgIIAEoAxIXCg91cGRhdGVkX3VuaXhfbXMYCSABKAMSDwoHbmV0d29yaxgKIAEoCSLSAQoLSW5jb21pbmdTbXMSCgoCaWQYASABKAMSEwoLc2VuZGVyX2ltc2kYAiABKAkSEwoLZGVzdGluYXRpb24YAyABKAkSDAoEdGV4dBgEIAEoCRIOCgZkZXRhaWwYBSABKAkSFwoPY3JlYXRlZF91bml4X21zGAYgASgDEh0KEGZvcndhcmRlZF9zbXNfaWQYByABKANIAIgBARIVCghycF9jYXVzZRgIIAEoDUgBiAEBQhMKEV9mb3J3YXJkZWRfc21zX2lkQgsKCV9ycF9jYXVzZSJuCgdTbXNMaXN0EjAKCG1lc3NhZ2VzGAEgAygLMh4uaWRlbi5vcGVyYXRpb25zLnYxLlNtc01lc3NhZ2USMQoIaW5jb21pbmcYAiADKAsyHy5pZGVuLm9wZXJhdGlvbnMudjEuSW5jb21pbmdTbXMiVQoQU3RhcnRDYWxsUmVxdWVzdBIWCg5yZWNpcGllbnRfaW1zaRgBIAEoCRIVCg1jYWxsZXJfbnVtYmVyGAIgASgJEhIKCnJlcXVlc3RfaWQYAyABKAkimgIKCkNhbGxSZWNvcmQSCgoCaWQYASABKAMSFgoOcmVjaXBpZW50X2ltc2kYAiABKAkSFQoNY2FsbGVyX251bWJlchgDIAEoCRIsCgVzdGF0ZRgEIAEoDjIdLmlkZW4ub3BlcmF0aW9ucy52MS5DYWxsU3RhdGUSDgoGZGV0YWlsGAUgASgJEhcKD2NyZWF0ZWRfdW5peF9tcxgGIAEoAxIXCg91cGRhdGVkX3VuaXhfbXMYByABKAMSDwoHbmV0d29yaxgIIAEoCRIeChZjYW5jZWxsYXRpb25fcmVxdWVzdGVkGAkgASgIEhkKEW1vYmlsZV9vcmlnaW5hdGVkGAogASgIEhUKDWNhbGxlZF9udW1iZXIYCyABKAkiOQoIQ2FsbExpc3QSLQoFY2FsbHMYASADKAsyHi5pZGVuLm9wZXJhdGlvbnMudjEuQ2FsbFJlY29yZCKQAQoNUmVjb3JkUmVxdWVzdBIsCgRraW5kGAEgASgOMh4uaWRlbi5vcGVyYXRpb25zLnYxLlJlY29yZEtpbmQSCgoCaWQYAiABKAMSHwoSYmVmb3JlX2FjdGl2aXR5X2lkGAMgASgDSACIAQESDQoFbGltaXQYBCABKA1CFQoTX2JlZm9yZV9hY3Rpdml0eV9pZCLLBAoLUmVjb3JkUXVlcnkSLAoEa2luZBgBIAEoDjIeLmlkZW4ub3BlcmF0aW9ucy52MS5SZWNvcmRLaW5kEhYKCWJlZm9yZV9pZBgCIAEoA0gAiAEBEg0KBWxpbWl0GAMgASgNEgwKBHRleHQYBCABKAkSDAoEaW1zaRgFIAEoCRIOCgZydW5faWQYBiABKAkSEgoKc2Vzc2lvbl9pZBgHIAEoCRIaCg1zaW5jZV91bml4X21zGAggASgDSAGIAQESGgoNdW50aWxfdW5peF9tcxgJIAEoA0gCiAEBEhIKBXN0YXRlGAogASgFSAOIAQESFQoIZ3JvdXBfaWQYCyABKA1IBIgBARIPCgduZXR3b3JrGAwgASgJEhUKCHBob25lX2lkGA0gASgDSAWIAQESFQoIYWZ0ZXJfaWQYDiABKANIBogBARI0CgxyZWxhdGVkX2tpbmQYDyABKA4yHi5pZGVuLm9wZXJhdGlvbnMudjEuUmVjb3JkS2luZBIXCgpyZWxhdGVkX2lkGBAgASgDSAeIAQESHgoRbW9iaWxlX29yaWdpbmF0ZWQYESABKAhICIgBARIOCgZzdGF0ZXMYEiADKAVCDAoKX2JlZm9yZV9pZEIQCg5fc2luY2VfdW5peF9tc0IQCg5fdW50aWxfdW5peF9tc0IICgZfc3RhdGVCCwoJX2dyb3VwX2lkQgsKCV9waG9uZV9pZEILCglfYWZ0ZXJfaWRCDQoLX3JlbGF0ZWRfaWRCFAoSX21vYmlsZV9vcmlnaW5hdGVkIskCCgpSZWNvcmRQYWdlEi0KBWNhbGxzGAEgAygLMh4uaWRlbi5vcGVyYXRpb25zLnYxLkNhbGxSZWNvcmQSKwoDc21zGAIgAygLMh4uaWRlbi5vcGVyYXRpb25zLnYxLlNtc01lc3NhZ2USNQoMaW5jb21pbmdfc21zGAMgAygLMh8uaWRlbi5vcGVyYXRpb25zLnYxLkluY29taW5nU21zEjIKCGRpc3BhdGNoGAQgAygLMiAuaWRlbi5vcGVyYXRpb25zLnYxLkRpc3BhdGNoQ2FsbBItCghjYXB0dXJlcxgFIAMoCzIbLmlkZW4ub3BlcmF0aW9ucy52MS5DYXB0dXJlEhsKDm5leHRfYmVmb3JlX2lkGAYgASgDSACIAQESFQoNdG90YWxfbWF0Y2hlcxgHIAEoBEIRCg9fbmV4dF9iZWZvcmVfaWQicAoOUmVjb3JkQWN0aXZpdHkSCgoCaWQYASABKAMSDwoHdW5peF9tcxgCIAEoAxINCgVzdGF0ZRgDIAEoBRIOCgZkZXRhaWwYBCABKAkSDgoGcnVuX2lkGAUgASgJEhIKCmhpc3RvcmljYWwYBiABKAgiWAoNUmVjb3JkU2Vzc2lvbhIOCgZydW5faWQYASABKAkSEgoKc2Vzc2lvbl9pZBgCIAEoCRIMCgRyb2xlGAMgASgJEhUKDWZpcnN0X3VuaXhfbXMYBCABKAMiyQUKDFJlY29yZERldGFpbBIsCgRraW5kGAEgASgOMh4uaWRlbi5vcGVyYXRpb25zLnYxLlJlY29yZEtpbmQSCgoCaWQYAiABKAMSLAoEY2FsbBgDIAEoCzIeLmlkZW4ub3BlcmF0aW9ucy52MS5DYWxsUmVjb3JkEisKA3NtcxgEIAEoCzIeLmlkZW4ub3BlcmF0aW9ucy52MS5TbXNNZXNzYWdlEjUKDGluY29taW5nX3NtcxgFIAEoCzIfLmlkZW4ub3BlcmF0aW9ucy52MS5JbmNvbWluZ1NtcxIyCghkaXNwYXRjaBgGIAEoCzIgLmlkZW4ub3BlcmF0aW9ucy52MS5EaXNwYXRjaENhbGwSLAoHY2FwdHVyZRgHIAEoCzIbLmlkZW4ub3BlcmF0aW9ucy52MS5DYXB0dXJlEjQKCGFjdGl2aXR5GAggAygLMiIuaWRlbi5vcGVyYXRpb25zLnYxLlJlY29yZEFjdGl2aXR5EjMKCHNlc3Npb25zGAkgAygLMiEuaWRlbi5vcGVyYXRpb25zLnYxLlJlY29yZFNlc3Npb24SKQoGcGhvbmVzGAogAygLMhkuaWRlbi5vcGVyYXRpb25zLnYxLlBob25lEjUKEHJlbGF0ZWRfY2FwdHVyZXMYCyADKAsyGy5pZGVuLm9wZXJhdGlvbnMudjEuQ2FwdHVyZRIkChduZXh0X2JlZm9yZV9hY3Rpdml0eV9pZBgMIAEoA0gAiAEBEhgKEGhpc3RvcnlfY29tcGxldGUYDSABKAgSLQoFbGlua3MYDiADKAsyHi5pZGVuLm9wZXJhdGlvbnMudjEuUmVjb3JkTGluaxIzCgVtZWRpYRgPIAMoCzIkLmlkZW4ub3BlcmF0aW9ucy52MS5NZWRpYURpYWdub3N0aWNzQhoKGF9uZXh0X2JlZm9yZV9hY3Rpdml0eV9pZCJVCgpSZWNvcmRMaW5rEiwKBGtpbmQYASABKA4yHi5pZGVuLm9wZXJhdGlvbnMudjEuUmVjb3JkS2luZBIKCgJpZBgCIAEoAxINCgVsYWJlbBgDIAEoCSKAAQoMQ2FwdHVyZVVzYWdlEhIKCnVzZWRfYnl0ZXMYASABKAQSEgoKdXNlZF9maWxlcxgCIAEoBBIRCgltYXhfYnl0ZXMYAyABKAQSEQoJbWF4X2ZpbGVzGAQgASgEEhEKCWRpcmVjdG9yeRgFIAEoCRIPCgd1bml4X21zGAYgASgDItYDChBNZWRpYURpYWdub3N0aWNzEhIKCnNlc3Npb25faWQYASABKAkSFwoPc2FtcGxlZF91bml4X21zGAIgASgDEhUKDWxvY2FsX2FkZHJlc3MYAyABKAkSFgoOcmVtb3RlX2FkZHJlc3MYBCABKAkSDQoFY29kZWMYBSABKAkSEwoLZHVyYXRpb25fbXMYBiABKAQSDwoHaWRsZV9tcxgHIAEoBBIWCg5ydHBfdHhfcGFja2V0cxgIIAEoBBIWCg5ydHBfcnhfcGFja2V0cxgJIAEoBBIeChZydHBfcnhfZHJvcHBlZF9wYWNrZXRzGAogASgEEiUKHXJ0cF9sYXRlX29yX2R1cGxpY2F0ZV9wYWNrZXRzGAsgASgEEhsKE3J0cF9taXNzaW5nX3BhY2tldHMYDCABKAQSHAoUZ2F0ZXdheV92b2ljZV9mcmFtZXMYDSABKAQSHgoWZ2F0ZXdheV9zaWxlbmNlX2ZyYW1lcxgOIAEoBBIXCg9kZWNvZGVfZmFpbHVyZXMYDyABKAQSFgoOZXJhc3VyZV9mcmFtZXMYECABKAQSHgoWcnRwX3R4X3NpbGVuY2VfcGFja2V0cxgRIAEoBBIOCgZydW5faWQYEiABKAkiTQoUSHViQ29ubmVjdGlvblJlcXVlc3QSDwoHZW5hYmxlZBgBIAEoCBIQCghlbmRwb2ludBgCIAEoCRISCgpjcmVkZW50aWFsGAMgASgJIksKCkh1Yk1hcHBpbmcSFgoObG9jYWxfZ3JvdXBfaWQYASABKA0SFAoMaHViX2dyb3VwX2lkGAIgASgJEg8KB2VuYWJsZWQYAyABKAgirgEKDEh1YlRhbGtncm91cBIKCgJpZBgBIAEoCRIMCgRuYW1lGAIgASgJEhMKC2Rlc2NyaXB0aW9uGAMgASgJEhEKCWlzX3B1YmxpYxgEIAEoCBISCgpjYW5fbGlzdGVuGAUgASgIEhQKDGNhbl90cmFuc21pdBgGIAEoCBIOCgZqb2luZWQYByABKAgSDwoHc3BlYWtlchgIIAEoCRIRCgl0YWxrZXJfaWQYCSABKA0i+QEKDUh1YlRhbGtncm91cHMSNQoFc3RhdGUYASABKA4yJi5pZGVuLm9wZXJhdGlvbnMudjEuSHViQ29ubmVjdGlvblN0YXRlEhAKCGVuZHBvaW50GAIgASgJEhYKDmNyZWRlbnRpYWxfc2V0GAMgASgIEg4KBmRldGFpbBgEIAEoCRIwCgZncm91cHMYBSADKAsyIC5pZGVuLm9wZXJhdGlvbnMudjEuSHViVGFsa2dyb3VwEjAKCG1hcHBpbmdzGAYgAygLMh4uaWRlbi5vcGVyYXRpb25zLnYxLkh1Yk1hcHBpbmcSEwoLbWVkaWFfcmVhZHkYByABKAgixgEKDENvbnNvbGVJbnB1dBI7CgZsaXN0ZW4YASABKAsyKS5pZGVuLm9wZXJhdGlvbnMudjEuTGlzdGVuRGlzcGF0Y2hSZXF1ZXN0SAASMwoOc3RvcF9saXN0ZW5pbmcYAiABKAsyGS5pZGVuLm9wZXJhdGlvbnMudjEuRW1wdHlIABI5CgVhdWRpbxgDIAEoCzIoLmlkZW4ub3BlcmF0aW9ucy52MS5EaXNwYXRjaEF1ZGlvUmVxdWVzdEgAQgkKB3JlcXVlc3Qi1gEKDUNvbnNvbGVVcGRhdGUSMAoIc25hcHNob3QYASABKAsyHC5pZGVuLm9wZXJhdGlvbnMudjEuU25hcHNob3RIABI3CgVhdWRpbxgCIAEoCzImLmlkZW4ub3BlcmF0aW9ucy52MS5EaXNwYXRjaEF1ZGlvQ2h1bmtIABI4CgZ1cGxvYWQYAyABKAsyJi5pZGVuLm9wZXJhdGlvbnMudjEuQ29uc29sZUF1ZGlvUmVzdWx0SAASFgoMbGlzdGVuX2Vycm9yGAQgASgJSABCCAoGdXBkYXRlIlkKEkNvbnNvbGVBdWRpb1Jlc3VsdBITCgtkaXNwYXRjaF9pZBgBIAEoAxIQCghzZXF1ZW5jZRgCIAEoBBISCgVlcnJvchgDIAEoCUgAiAEBQggKBl9lcnJvciq2AQoNRGlzcGF0Y2hTdGF0ZRIeChpESVNQQVRDSF9TVEFURV9VTlNQRUNJRklFRBAAEhkKFURJU1BBVENIX1NUQVRFX1FVRVVFRBABEhkKFURJU1BBVENIX1NUQVRFX1BBR0lORxACEhoKFkRJU1BBVENIX1NUQVRFX0dSQU5URUQQAxIYChRESVNQQVRDSF9TVEFURV9FTkRFRBAEEhkKFURJU1BBVENIX1NUQVRFX0ZBSUxFRBAFKq0BCgxJZGVudGl0eUtpbmQSHQoZSURFTlRJVFlfS0lORF9VTlNQRUNJRklFRBAAEhYKEklERU5USVRZX0tJTkRfVE1TSRABEhgKFElERU5USVRZX0tJTkRfT1BBUVVFEAISFgoSSURFTlRJVFlfS0lORF9JTVNJEAMSFgoSSURFTlRJVFlfS0lORF9JTUVJEAQSHAoYSURFTlRJVFlfS0lORF9JTkRJVklEVUFMEAUqmwEKDERlY29kZVN0YXR1cxIdChlERUNPREVfU1RBVFVTX1VOU1BFQ0lGSUVEEAASGQoVREVDT0RFX1NUQVRVU19ERUNPREVEEAESGQoVREVDT0RFX1NUQVRVU19QQVJUSUFMEAISGQoVREVDT0RFX1NUQVRVU19VTktOT1dOEAMSGwoXREVDT0RFX1NUQVRVU19NQUxGT1JNRUQQBCpUCglEaXJlY3Rpb24SGQoVRElSRUNUSU9OX1VOU1BFQ0lGSUVEEAASFAoQRElSRUNUSU9OX1VQTElOSxABEhYKEkRJUkVDVElPTl9ET1dOTElOSxACKpABCglJbnRlZ3JpdHkSGQoVSU5URUdSSVRZX1VOU1BFQ0lGSUVEEAASFwoTSU5URUdSSVRZX0NSQ19WQUxJRBABEhgKFElOVEVHUklUWV9DUkNfRkFJTEVEEAISGgoWSU5URUdSSVRZX1RYX1NVQk1JVFRFRBADEhkKFUlOVEVHUklUWV9OT1RfQ0hFQ0tFRBAEKpsBCglMaWZlY3ljbGUSGQoVTElGRUNZQ0xFX1VOU1BFQ0lGSUVEEAASFQoRTElGRUNZQ0xFX1NUT1BQRUQQARIWChJMSUZFQ1lDTEVfU1RBUlRJTkcQAhIVChFMSUZFQ1lDTEVfUlVOTklORxADEhYKEkxJRkVDWUNMRV9TVE9QUElORxAEEhUKEUxJRkVDWUNMRV9GQVVMVEVEEAUqbwoKRXZlbnRMZXZlbBIbChdFVkVOVF9MRVZFTF9VTlNQRUNJRklFRBAAEhQKEEVWRU5UX0xFVkVMX0lORk8QARIXChNFVkVOVF9MRVZFTF9XQVJOSU5HEAISFQoRRVZFTlRfTEVWRUxfRVJST1IQAypiCg1Db250cm9sQWN0aW9uEh4KGkNPTlRST0xfQUNUSU9OX1VOU1BFQ0lGSUVEEAASFwoTQ09OVFJPTF9BQ1RJT05fU1RPUBABEhgKFENPTlRST0xfQUNUSU9OX1NUQVJUEAIqZwoNUGhvbmVBY3Rpdml0eRIeChpQSE9ORV9BQ1RJVklUWV9VTlNQRUNJRklFRBAAEhkKFVBIT05FX0FDVElWSVRZX0FDVElWRRABEhsKF1BIT05FX0FDVElWSVRZX0lOQUNUSVZFEAIqhQEKE1JlZ2lzdHJhdGlvblNlcnZpY2USJAogUkVHSVNUUkFUSU9OX1NFUlZJQ0VfVU5TUEVDSUZJRUQQABIhCh1SRUdJU1RSQVRJT05fU0VSVklDRV9ESVNQQVRDSBABEiUKIVJFR0lTVFJBVElPTl9TRVJWSUNFX0lOVEVSQ09OTkVDVBACKoECChFSZWdpc3RyYXRpb25TdGF0ZRIiCh5SRUdJU1RSQVRJT05fU1RBVEVfVU5TUEVDSUZJRUQQABIgChxSRUdJU1RSQVRJT05fU1RBVEVfUkVRVUVTVEVEEAESIgoeUkVHSVNUUkFUSU9OX1NUQVRFX0FDQ0VQVF9TRU5UEAISIQodUkVHSVNUUkFUSU9OX1NUQVRFX1JFR0lTVEVSRUQQAxIfChtSRUdJU1RSQVRJT05fU1RBVEVfUkVKRUNURUQQBBIdChlSRUdJU1RSQVRJT05fU1RBVEVfRkFJTEVEEAUSHwobUkVHSVNUUkFUSU9OX1NUQVRFX0RFVEFDSEVEEAYqtQEKCFNtc1N0YXRlEhkKFVNNU19TVEFURV9VTlNQRUNJRklFRBAAEhQKEFNNU19TVEFURV9RVUVVRUQQARIUChBTTVNfU1RBVEVfUEFHSU5HEAISFQoRU01TX1NUQVRFX1NFTkRJTkcQAxIcChhTTVNfU1RBVEVfV0FJVElOR19SRVBPUlQQBBIXChNTTVNfU1RBVEVfREVMSVZFUkVEEAUSFAoQU01TX1NUQVRFX0ZBSUxFRBAGKv0BCglDYWxsU3RhdGUSGgoWQ0FMTF9TVEFURV9VTlNQRUNJRklFRBAAEhUKEUNBTExfU1RBVEVfUVVFVUVEEAESFQoRQ0FMTF9TVEFURV9QQUdJTkcQAhIUChBDQUxMX1NUQVRFX1NFVFVQEAMSFgoSQ0FMTF9TVEFURV9SSU5HSU5HEAQSFwoTQ0FMTF9TVEFURV9DTEVBUklORxAFEhQKEENBTExfU1RBVEVfRU5ERUQQBhIVChFDQUxMX1NUQVRFX0ZBSUxFRBAHEhgKFENBTExfU1RBVEVfQ0FQVFVSSU5HEAgSGAoUQ0FMTF9TVEFURV9DT05ORUNURUQQCSqlAQoKUmVjb3JkS2luZBIbChdSRUNPUkRfS0lORF9VTlNQRUNJRklFRBAAEhQKEFJFQ09SRF9LSU5EX0NBTEwQARITCg9SRUNPUkRfS0lORF9TTVMQAhIcChhSRUNPUkRfS0lORF9JTkNPTUlOR19TTVMQAxIYChRSRUNPUkRfS0lORF9ESVNQQVRDSBAEEhcKE1JFQ09SRF9LSU5EX0NBUFRVUkUQBSqnAQoSSHViQ29ubmVjdGlvblN0YXRlEiEKHUhVQl9DT05ORUNUSU9OX1NUQVRFX0RJU0FCTEVEEAASIwofSFVCX0NPTk5FQ1RJT05fU1RBVEVfQ09OTkVDVElORxABEiIKHkhVQl9DT05ORUNUSU9OX1NUQVRFX0NPTk5FQ1RFRBACEiUKIUhVQl9DT05ORUNUSU9OX1NUQVRFX0RJU0NPTk5FQ1RFRBADMrAVCgpPcGVyYXRpb25zElAKEEdldEh1YlRhbGtncm91cHMSGS5pZGVuLm9wZXJhdGlvbnMudjEuRW1wdHkaIS5pZGVuLm9wZXJhdGlvbnMudjEuSHViVGFsa2dyb3VwcxJlChZDb25maWd1cmVIdWJUYWxrZ3JvdXBzEiguaWRlbi5vcGVyYXRpb25zLnYxLkh1YkNvbm5lY3Rpb25SZXF1ZXN0GiEuaWRlbi5vcGVyYXRpb25zLnYxLkh1YlRhbGtncm91cHMSWwoWU2V0SHViVGFsa2dyb3VwTWFwcGluZxIeLmlkZW4ub3BlcmF0aW9ucy52MS5IdWJNYXBwaW5nGiEuaWRlbi5vcGVyYXRpb25zLnYxLkh1YlRhbGtncm91cHMSTgoPR2V0Q2FwdHVyZVVzYWdlEhkuaWRlbi5vcGVyYXRpb25zLnYxLkVtcHR5GiAuaWRlbi5vcGVyYXRpb25zLnYxLkNhcHR1cmVVc2FnZRJQCglHZXRSZWNvcmQSIS5pZGVuLm9wZXJhdGlvbnMudjEuUmVjb3JkUmVxdWVzdBogLmlkZW4ub3BlcmF0aW9ucy52MS5SZWNvcmREZXRhaWwSTgoLTGlzdFJlY29yZHMSHy5pZGVuLm9wZXJhdGlvbnMudjEuUmVjb3JkUXVlcnkaHi5pZGVuLm9wZXJhdGlvbnMudjEuUmVjb3JkUGFnZRJGCgtHZXRTbmFwc2hvdBIZLmlkZW4ub3BlcmF0aW9ucy52MS5FbXB0eRocLmlkZW4ub3BlcmF0aW9ucy52MS5TbmFwc2hvdBJCCgVXYXRjaBIZLmlkZW4ub3BlcmF0aW9ucy52MS5FbXB0eRocLmlkZW4ub3BlcmF0aW9ucy52MS5TbmFwc2hvdDABElkKD0xpc3RTdWJzY3JpYmVycxIiLmlkZW4ub3BlcmF0aW9ucy52MS5EaXJlY3RvcnlRdWVyeRoiLmlkZW4ub3BlcmF0aW9ucy52MS5TdWJzY3JpYmVyTGlzdBJXChBDcmVhdGVTdWJzY3JpYmVyEiMuaWRlbi5vcGVyYXRpb25zLnYxLlN1YnNjcmliZXJXcml0ZRoeLmlkZW4ub3BlcmF0aW9ucy52MS5TdWJzY3JpYmVyElcKEFVwZGF0ZVN1YnNjcmliZXISIy5pZGVuLm9wZXJhdGlvbnMudjEuU3Vic2NyaWJlcldyaXRlGh4uaWRlbi5vcGVyYXRpb25zLnYxLlN1YnNjcmliZXISWgoQRGVsZXRlU3Vic2NyaWJlchIrLmlkZW4ub3BlcmF0aW9ucy52MS5EZWxldGVTdWJzY3JpYmVyUmVxdWVzdBoZLmlkZW4ub3BlcmF0aW9ucy52MS5FbXB0eRJPCgpMaXN0UGhvbmVzEiIuaWRlbi5vcGVyYXRpb25zLnYxLkRpcmVjdG9yeVF1ZXJ5Gh0uaWRlbi5vcGVyYXRpb25zLnYxLlBob25lTGlzdBJDCghHZXRQaG9uZRIcLmlkZW4ub3BlcmF0aW9ucy52MS5SZWNvcmRJZBoZLmlkZW4ub3BlcmF0aW9ucy52MS5QaG9uZRJUChFMaXN0UmVnaXN0cmF0aW9ucxIZLmlkZW4ub3BlcmF0aW9ucy52MS5FbXB0eRokLmlkZW4ub3BlcmF0aW9ucy52MS5SZWdpc3RyYXRpb25MaXN0EkwKCUxpbmtQaG9uZRIkLmlkZW4ub3BlcmF0aW9ucy52MS5MaW5rUGhvbmVSZXF1ZXN0GhkuaWRlbi5vcGVyYXRpb25zLnYxLlBob25lElEKDExpc3RNZXNzYWdlcxIgLmlkZW4ub3BlcmF0aW9ucy52MS5NZXNzYWdlUXVlcnkaHy5pZGVuLm9wZXJhdGlvbnMudjEuTWVzc2FnZVBhZ2USSQoKR2V0TWVzc2FnZRIcLmlkZW4ub3BlcmF0aW9ucy52MS5SZWNvcmRJZBodLmlkZW4ub3BlcmF0aW9ucy52MS5MM01lc3NhZ2USSwoKTGlzdEV2ZW50cxIeLmlkZW4ub3BlcmF0aW9ucy52MS5FdmVudFF1ZXJ5Gh0uaWRlbi5vcGVyYXRpb25zLnYxLkV2ZW50UGFnZRJKCgxMaXN0Q2FwdHVyZXMSGS5pZGVuLm9wZXJhdGlvbnMudjEuRW1wdHkaHy5pZGVuLm9wZXJhdGlvbnMudjEuQ2FwdHVyZUxpc3QSUAoHQ29udHJvbBIiLmlkZW4ub3BlcmF0aW9ucy52MS5Db250cm9sUmVxdWVzdBohLmlkZW4ub3BlcmF0aW9ucy52MS5Db21tYW5kUmVzdWx0Ek0KB1NlbmRTbXMSIi5pZGVuLm9wZXJhdGlvbnMudjEuU2VuZFNtc1JlcXVlc3QaHi5pZGVuLm9wZXJhdGlvbnMudjEuU21zTWVzc2FnZRJBCgdMaXN0U21zEhkuaWRlbi5vcGVyYXRpb25zLnYxLkVtcHR5GhsuaWRlbi5vcGVyYXRpb25zLnYxLlNtc0xpc3QSUQoJU3RhcnRDYWxsEiQuaWRlbi5vcGVyYXRpb25zLnYxLlN0YXJ0Q2FsbFJlcXVlc3QaHi5pZGVuLm9wZXJhdGlvbnMudjEuQ2FsbFJlY29yZBJHCgdFbmRDYWxsEhwuaWRlbi5vcGVyYXRpb25zLnYxLlJlY29yZElkGh4uaWRlbi5vcGVyYXRpb25zLnYxLkNhbGxSZWNvcmQSRAoJTGlzdENhbGxzEhkuaWRlbi5vcGVyYXRpb25zLnYxLkVtcHR5GhwuaWRlbi5vcGVyYXRpb25zLnYxLkNhbGxMaXN0ElsKDVN0YXJ0RGlzcGF0Y2gSKC5pZGVuLm9wZXJhdGlvbnMudjEuU3RhcnREaXNwYXRjaFJlcXVlc3QaIC5pZGVuLm9wZXJhdGlvbnMudjEuRGlzcGF0Y2hDYWxsEmEKE0JlZ2luRGlzcGF0Y2hTcGVlY2gSKC5pZGVuLm9wZXJhdGlvbnMudjEuU3RhcnREaXNwYXRjaFJlcXVlc3QaIC5pZGVuLm9wZXJhdGlvbnMudjEuRGlzcGF0Y2hDYWxsElgKEVB1c2hEaXNwYXRjaEF1ZGlvEiguaWRlbi5vcGVyYXRpb25zLnYxLkRpc3BhdGNoQXVkaW9SZXF1ZXN0GhkuaWRlbi5vcGVyYXRpb25zLnYxLkVtcHR5EmUKDkxpc3RlbkRpc3BhdGNoEikuaWRlbi5vcGVyYXRpb25zLnYxLkxpc3RlbkRpc3BhdGNoUmVxdWVzdBomLmlkZW4ub3BlcmF0aW9ucy52MS5EaXNwYXRjaEF1ZGlvQ2h1bmswARJNCgtFbmREaXNwYXRjaBIcLmlkZW4ub3BlcmF0aW9ucy52MS5SZWNvcmRJZBogLmlkZW4ub3BlcmF0aW9ucy52MS5EaXNwYXRjaENhbGwSTwoMTGlzdERpc3BhdGNoEhkuaWRlbi5vcGVyYXRpb25zLnYxLkVtcHR5GiQuaWRlbi5vcGVyYXRpb25zLnYxLkRpc3BhdGNoQ2FsbExpc3QSTQoLR2V0RGlzcGF0Y2gSHC5pZGVuLm9wZXJhdGlvbnMudjEuUmVjb3JkSWQaIC5pZGVuLm9wZXJhdGlvbnMudjEuRGlzcGF0Y2hDYWxsYgZwcm90bzM", [file_google_protobuf_struct]);
/**
* Describes the message iden.operations.v1.Subscriber.
* Use `create(SubscriberSchema)` to create a new message.
*/
var SubscriberSchema = /*@__PURE__*/ messageDesc(file_operations, 9);
/**
* Describes the message iden.operations.v1.Snapshot.
* Use `create(SnapshotSchema)` to create a new message.
*/
var SnapshotSchema = /*@__PURE__*/ messageDesc(file_operations, 26);
/**
* @generated from enum iden.operations.v1.DispatchState
*/
var DispatchState = /* @__PURE__ */ function(DispatchState) {
	/**
	* @generated from enum value: DISPATCH_STATE_UNSPECIFIED = 0;
	*/
	DispatchState[DispatchState["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: DISPATCH_STATE_QUEUED = 1;
	*/
	DispatchState[DispatchState["QUEUED"] = 1] = "QUEUED";
	/**
	* @generated from enum value: DISPATCH_STATE_PAGING = 2;
	*/
	DispatchState[DispatchState["PAGING"] = 2] = "PAGING";
	/**
	* @generated from enum value: DISPATCH_STATE_GRANTED = 3;
	*/
	DispatchState[DispatchState["GRANTED"] = 3] = "GRANTED";
	/**
	* @generated from enum value: DISPATCH_STATE_ENDED = 4;
	*/
	DispatchState[DispatchState["ENDED"] = 4] = "ENDED";
	/**
	* @generated from enum value: DISPATCH_STATE_FAILED = 5;
	*/
	DispatchState[DispatchState["FAILED"] = 5] = "FAILED";
	return DispatchState;
}({});
/**
* @generated from enum iden.operations.v1.IdentityKind
*/
var IdentityKind = /* @__PURE__ */ function(IdentityKind) {
	/**
	* @generated from enum value: IDENTITY_KIND_UNSPECIFIED = 0;
	*/
	IdentityKind[IdentityKind["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: IDENTITY_KIND_TMSI = 1;
	*/
	IdentityKind[IdentityKind["TMSI"] = 1] = "TMSI";
	/**
	* @generated from enum value: IDENTITY_KIND_OPAQUE = 2;
	*/
	IdentityKind[IdentityKind["OPAQUE"] = 2] = "OPAQUE";
	/**
	* @generated from enum value: IDENTITY_KIND_IMSI = 3;
	*/
	IdentityKind[IdentityKind["IMSI"] = 3] = "IMSI";
	/**
	* @generated from enum value: IDENTITY_KIND_IMEI = 4;
	*/
	IdentityKind[IdentityKind["IMEI"] = 4] = "IMEI";
	/**
	* @generated from enum value: IDENTITY_KIND_INDIVIDUAL = 5;
	*/
	IdentityKind[IdentityKind["INDIVIDUAL"] = 5] = "INDIVIDUAL";
	return IdentityKind;
}({});
/**
* @generated from enum iden.operations.v1.Direction
*/
var Direction = /* @__PURE__ */ function(Direction) {
	/**
	* @generated from enum value: DIRECTION_UNSPECIFIED = 0;
	*/
	Direction[Direction["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: DIRECTION_UPLINK = 1;
	*/
	Direction[Direction["UPLINK"] = 1] = "UPLINK";
	/**
	* @generated from enum value: DIRECTION_DOWNLINK = 2;
	*/
	Direction[Direction["DOWNLINK"] = 2] = "DOWNLINK";
	return Direction;
}({});
/**
* @generated from enum iden.operations.v1.Lifecycle
*/
var Lifecycle = /* @__PURE__ */ function(Lifecycle) {
	/**
	* @generated from enum value: LIFECYCLE_UNSPECIFIED = 0;
	*/
	Lifecycle[Lifecycle["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: LIFECYCLE_STOPPED = 1;
	*/
	Lifecycle[Lifecycle["STOPPED"] = 1] = "STOPPED";
	/**
	* @generated from enum value: LIFECYCLE_STARTING = 2;
	*/
	Lifecycle[Lifecycle["STARTING"] = 2] = "STARTING";
	/**
	* @generated from enum value: LIFECYCLE_RUNNING = 3;
	*/
	Lifecycle[Lifecycle["RUNNING"] = 3] = "RUNNING";
	/**
	* @generated from enum value: LIFECYCLE_STOPPING = 4;
	*/
	Lifecycle[Lifecycle["STOPPING"] = 4] = "STOPPING";
	/**
	* @generated from enum value: LIFECYCLE_FAULTED = 5;
	*/
	Lifecycle[Lifecycle["FAULTED"] = 5] = "FAULTED";
	return Lifecycle;
}({});
/**
* @generated from enum iden.operations.v1.RegistrationService
*/
var RegistrationService = /* @__PURE__ */ function(RegistrationService) {
	/**
	* @generated from enum value: REGISTRATION_SERVICE_UNSPECIFIED = 0;
	*/
	RegistrationService[RegistrationService["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: REGISTRATION_SERVICE_DISPATCH = 1;
	*/
	RegistrationService[RegistrationService["DISPATCH"] = 1] = "DISPATCH";
	/**
	* @generated from enum value: REGISTRATION_SERVICE_INTERCONNECT = 2;
	*/
	RegistrationService[RegistrationService["INTERCONNECT"] = 2] = "INTERCONNECT";
	return RegistrationService;
}({});
/**
* @generated from enum iden.operations.v1.RegistrationState
*/
var RegistrationState = /* @__PURE__ */ function(RegistrationState) {
	/**
	* @generated from enum value: REGISTRATION_STATE_UNSPECIFIED = 0;
	*/
	RegistrationState[RegistrationState["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: REGISTRATION_STATE_REQUESTED = 1;
	*/
	RegistrationState[RegistrationState["REQUESTED"] = 1] = "REQUESTED";
	/**
	* @generated from enum value: REGISTRATION_STATE_ACCEPT_SENT = 2;
	*/
	RegistrationState[RegistrationState["ACCEPT_SENT"] = 2] = "ACCEPT_SENT";
	/**
	* @generated from enum value: REGISTRATION_STATE_REGISTERED = 3;
	*/
	RegistrationState[RegistrationState["REGISTERED"] = 3] = "REGISTERED";
	/**
	* @generated from enum value: REGISTRATION_STATE_REJECTED = 4;
	*/
	RegistrationState[RegistrationState["REJECTED"] = 4] = "REJECTED";
	/**
	* @generated from enum value: REGISTRATION_STATE_FAILED = 5;
	*/
	RegistrationState[RegistrationState["FAILED"] = 5] = "FAILED";
	/**
	* @generated from enum value: REGISTRATION_STATE_DETACHED = 6;
	*/
	RegistrationState[RegistrationState["DETACHED"] = 6] = "DETACHED";
	return RegistrationState;
}({});
/**
* @generated from enum iden.operations.v1.SmsState
*/
var SmsState = /* @__PURE__ */ function(SmsState) {
	/**
	* @generated from enum value: SMS_STATE_UNSPECIFIED = 0;
	*/
	SmsState[SmsState["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: SMS_STATE_QUEUED = 1;
	*/
	SmsState[SmsState["QUEUED"] = 1] = "QUEUED";
	/**
	* @generated from enum value: SMS_STATE_PAGING = 2;
	*/
	SmsState[SmsState["PAGING"] = 2] = "PAGING";
	/**
	* @generated from enum value: SMS_STATE_SENDING = 3;
	*/
	SmsState[SmsState["SENDING"] = 3] = "SENDING";
	/**
	* @generated from enum value: SMS_STATE_WAITING_REPORT = 4;
	*/
	SmsState[SmsState["WAITING_REPORT"] = 4] = "WAITING_REPORT";
	/**
	* @generated from enum value: SMS_STATE_DELIVERED = 5;
	*/
	SmsState[SmsState["DELIVERED"] = 5] = "DELIVERED";
	/**
	* @generated from enum value: SMS_STATE_FAILED = 6;
	*/
	SmsState[SmsState["FAILED"] = 6] = "FAILED";
	return SmsState;
}({});
/**
* @generated from enum iden.operations.v1.CallState
*/
var CallState = /* @__PURE__ */ function(CallState) {
	/**
	* @generated from enum value: CALL_STATE_UNSPECIFIED = 0;
	*/
	CallState[CallState["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: CALL_STATE_QUEUED = 1;
	*/
	CallState[CallState["QUEUED"] = 1] = "QUEUED";
	/**
	* @generated from enum value: CALL_STATE_PAGING = 2;
	*/
	CallState[CallState["PAGING"] = 2] = "PAGING";
	/**
	* @generated from enum value: CALL_STATE_SETUP = 3;
	*/
	CallState[CallState["SETUP"] = 3] = "SETUP";
	/**
	* @generated from enum value: CALL_STATE_RINGING = 4;
	*/
	CallState[CallState["RINGING"] = 4] = "RINGING";
	/**
	* @generated from enum value: CALL_STATE_CLEARING = 5;
	*/
	CallState[CallState["CLEARING"] = 5] = "CLEARING";
	/**
	* @generated from enum value: CALL_STATE_ENDED = 6;
	*/
	CallState[CallState["ENDED"] = 6] = "ENDED";
	/**
	* @generated from enum value: CALL_STATE_FAILED = 7;
	*/
	CallState[CallState["FAILED"] = 7] = "FAILED";
	/**
	* @generated from enum value: CALL_STATE_CAPTURING = 8;
	*/
	CallState[CallState["CAPTURING"] = 8] = "CAPTURING";
	/**
	* @generated from enum value: CALL_STATE_CONNECTED = 9;
	*/
	CallState[CallState["CONNECTED"] = 9] = "CONNECTED";
	return CallState;
}({});
/**
* @generated from enum iden.operations.v1.RecordKind
*/
var RecordKind = /* @__PURE__ */ function(RecordKind) {
	/**
	* @generated from enum value: RECORD_KIND_UNSPECIFIED = 0;
	*/
	RecordKind[RecordKind["UNSPECIFIED"] = 0] = "UNSPECIFIED";
	/**
	* @generated from enum value: RECORD_KIND_CALL = 1;
	*/
	RecordKind[RecordKind["CALL"] = 1] = "CALL";
	/**
	* @generated from enum value: RECORD_KIND_SMS = 2;
	*/
	RecordKind[RecordKind["SMS"] = 2] = "SMS";
	/**
	* @generated from enum value: RECORD_KIND_INCOMING_SMS = 3;
	*/
	RecordKind[RecordKind["INCOMING_SMS"] = 3] = "INCOMING_SMS";
	/**
	* @generated from enum value: RECORD_KIND_DISPATCH = 4;
	*/
	RecordKind[RecordKind["DISPATCH"] = 4] = "DISPATCH";
	/**
	* @generated from enum value: RECORD_KIND_CAPTURE = 5;
	*/
	RecordKind[RecordKind["CAPTURE"] = 5] = "CAPTURE";
	return RecordKind;
}({});
/**
* Operations console API for one cell: subscribers, records, calls, SMS, dispatch and the hub.
*
* @generated from service iden.operations.v1.Operations
*/
var Operations = /*@__PURE__*/ serviceDesc(file_operations, 0);
// src/HealthStrip.svelte
function HealthStrip($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { snapshot, connected } = $$props;
		let running = derived(() => snapshot.lifecycle === Lifecycle.RUNNING);
		$$renderer.push(`<div class="health-strip" aria-label="Operational health"><span${attr_class("", void 0, { "healthy": connected })}><b>Console</b> ${escape_html(connected ? "Connected" : "Disconnected · data may be stale")}</span> <span${attr_class("", void 0, { "healthy": connected && running() })}><b>BTS</b> ${escape_html(label(Lifecycle[snapshot.lifecycle] || "Unknown"))}</span> <span><b>Last decoded uplink</b> ${escape_html(timestamp(snapshot.lastUplinkUnixMs))}</span></div>`);
	});
}
// node_modules/@connectrpc/connect-web/dist/esm/assert-fetch-api.js
/**
* Asserts that the fetch API is available.
*/
function assertFetchApi() {
	try {
		new Headers();
	} catch (_) {
		throw new Error("connect-web requires the fetch API. Are you running on an old version of Node.js? Node.js is not supported in Connect for Web - please stay tuned for Connect for Node.");
	}
}
// node_modules/@connectrpc/connect/dist/esm/protocol-grpc/validate-trailer.js
/**
* Validates a trailer for the gRPC and the gRPC-web protocol.
*
* If the trailer contains an error status, a ConnectError is
* thrown. It will include trailer and header in the error's
* "metadata" property.
*
* Throws a ConnectError with code "internal" if neither the trailer
* nor the header contain the Grpc-Status field.
*
* @private Internal code, does not follow semantic versioning.
*/
function validateTrailer(trailer, header) {
	const err = findTrailerError(trailer);
	if (err) {
		header.forEach((value, key) => {
			err.metadata.append(key, value);
		});
		throw err;
	}
	if (!header.has("Grpc-Status") && !trailer.has("Grpc-Status")) throw new ConnectError("protocol error: missing status", Code.Internal);
}
// node_modules/@connectrpc/connect/dist/esm/protocol-grpc-web/request-header.js
/**
* Creates headers for a gRPC-web request.
*
* @private Internal code, does not follow semantic versioning.
*/
function requestHeader(useBinaryFormat, timeoutMs, userProvidedHeaders, setUserAgent) {
	var _a, _b;
	const result = new Headers(userProvidedHeaders !== null && userProvidedHeaders !== void 0 ? userProvidedHeaders : {});
	result.set(headerContentType, useBinaryFormat ? contentTypeProto : contentTypeJson);
	result.set(headerXGrpcWeb, "1");
	const userAgent = (_b = (_a = result.get("User-Agent")) !== null && _a !== void 0 ? _a : result.get("X-User-Agent")) !== null && _b !== void 0 ? _b : "connect-es/2.2.0";
	result.set(headerXUserAgent, userAgent);
	if (setUserAgent) result.set(headerUserAgent, userAgent);
	if (timeoutMs !== void 0) result.set(headerTimeout, `${timeoutMs}m`);
	return result;
}
// node_modules/@connectrpc/connect/dist/esm/protocol-grpc/http-status.js
/**
* Determine the gRPC-web error code for the given HTTP status code.
* See https://github.com/grpc/grpc/blob/master/doc/http-grpc-status-mapping.md.
*
* @private Internal code, does not follow semantic versioning.
*/
function codeFromHttpStatus(httpStatus) {
	switch (httpStatus) {
		case 400: return Code.Internal;
		case 401: return Code.Unauthenticated;
		case 403: return Code.PermissionDenied;
		case 404: return Code.Unimplemented;
		case 429: return Code.Unavailable;
		case 502: return Code.Unavailable;
		case 503: return Code.Unavailable;
		case 504: return Code.Unavailable;
		default: return Code.Unknown;
	}
}
// node_modules/@connectrpc/connect/dist/esm/protocol-grpc-web/validate-response.js
/**
* Validates response status and header for the gRPC-web protocol.
*
* Throws a ConnectError if the header contains an error status,
* or if the HTTP status indicates an error.
*
* Returns an object that indicates whether a gRPC status was found
* in the response header. In this case, clients can not expect a
* trailer.
*
* @private Internal code, does not follow semantic versioning.
*/
function validateResponse(status, headers) {
	var _a;
	if (status >= 200 && status < 300) return {
		foundStatus: headers.has(headerGrpcStatus),
		headerError: findTrailerError(headers)
	};
	throw new ConnectError(decodeURIComponent((_a = headers.get("Grpc-Message")) !== null && _a !== void 0 ? _a : `HTTP ${status}`), codeFromHttpStatus(status), headers);
}
// node_modules/@connectrpc/connect-web/dist/esm/grpc-web-transport.js
var __await = function(v) {
	return this instanceof __await ? (this.v = v, this) : new __await(v);
};
var __asyncGenerator = function(thisArg, _arguments, generator) {
	if (!Symbol.asyncIterator) throw new TypeError("Symbol.asyncIterator is not defined.");
	var g = generator.apply(thisArg, _arguments || []), i, q = [];
	return i = Object.create((typeof AsyncIterator === "function" ? AsyncIterator : Object).prototype), verb("next"), verb("throw"), verb("return", awaitReturn), i[Symbol.asyncIterator] = function() {
		return this;
	}, i;
	function awaitReturn(f) {
		return function(v) {
			return Promise.resolve(v).then(f, reject);
		};
	}
	function verb(n, f) {
		if (g[n]) {
			i[n] = function(v) {
				return new Promise(function(a, b) {
					q.push([
						n,
						v,
						a,
						b
					]) > 1 || resume(n, v);
				});
			};
			if (f) i[n] = f(i[n]);
		}
	}
	function resume(n, v) {
		try {
			step(g[n](v));
		} catch (e) {
			settle(q[0][3], e);
		}
	}
	function step(r) {
		r.value instanceof __await ? Promise.resolve(r.value.v).then(fulfill, reject) : settle(q[0][2], r);
	}
	function fulfill(value) {
		resume("next", value);
	}
	function reject(value) {
		resume("throw", value);
	}
	function settle(f, v) {
		if (f(v), q.shift(), q.length) resume(q[0][0], q[0][1]);
	}
};
var fetchOptions = { redirect: "error" };
/**
* Create a Transport for the gRPC-web protocol. The protocol encodes
* trailers in the response body and makes unary and server-streaming
* methods available to web browsers. It uses the fetch API to make
* HTTP requests.
*
* Note that this transport does not implement the grpc-web-text format,
* which applies base64 encoding to the request and response bodies to
* support reading streaming responses from an XMLHttpRequest.
*/
function createGrpcWebTransport(options) {
	var _a;
	assertFetchApi();
	const useBinaryFormat = (_a = options.useBinaryFormat) !== null && _a !== void 0 ? _a : true;
	return {
		async unary(method, signal, timeoutMs, header, message, contextValues) {
			const { serialize, parse } = createClientMethodSerializers(method, useBinaryFormat, options.jsonOptions, options.binaryOptions);
			timeoutMs = timeoutMs === void 0 ? options.defaultTimeoutMs : timeoutMs <= 0 ? void 0 : timeoutMs;
			return await runUnaryCall({
				interceptors: options.interceptors,
				signal,
				timeoutMs,
				req: {
					stream: false,
					service: method.parent,
					method,
					requestMethod: "POST",
					url: createMethodUrl(options.baseUrl, method),
					header: requestHeader(useBinaryFormat, timeoutMs, header, false),
					contextValues: contextValues !== null && contextValues !== void 0 ? contextValues : createContextValues(),
					message
				},
				next: async (req) => {
					var _a;
					const response = await ((_a = options.fetch) !== null && _a !== void 0 ? _a : globalThis.fetch)(req.url, Object.assign(Object.assign({}, fetchOptions), {
						method: req.requestMethod,
						headers: req.header,
						signal: req.signal,
						body: encodeEnvelope(0, serialize(req.message))
					}));
					const { headerError } = validateResponse(response.status, response.headers);
					if (!response.body) {
						if (headerError !== void 0) throw headerError;
						throw "missing response body";
					}
					const reader = createEnvelopeReadableStream(response.body).getReader();
					let trailer;
					let message;
					for (;;) {
						const r = await reader.read();
						if (r.done) break;
						const { flags, data } = r.value;
						if ((flags & 1) === 1) throw new ConnectError(`protocol error: received unsupported compressed output`, Code.Internal);
						if (flags === 128) {
							if (trailer !== void 0) throw "extra trailer";
							trailer = trailerParse(data);
							continue;
						}
						if (message !== void 0) throw new ConnectError("extra message", Code.Unimplemented);
						message = parse(data);
					}
					if (trailer === void 0) {
						if (headerError !== void 0) throw headerError;
						throw new ConnectError("missing trailer", response.headers.has("Grpc-Status") ? Code.Unimplemented : Code.Unknown);
					}
					validateTrailer(trailer, response.headers);
					if (message === void 0) throw new ConnectError("missing message", trailer.has("Grpc-Status") ? Code.Unimplemented : Code.Unknown);
					return {
						stream: false,
						service: method.parent,
						method,
						header: response.headers,
						message,
						trailer
					};
				}
			});
		},
		async stream(method, signal, timeoutMs, header, input, contextValues) {
			const { serialize, parse } = createClientMethodSerializers(method, useBinaryFormat, options.jsonOptions, options.binaryOptions);
			function parseResponseBody(body, foundStatus, trailerTarget, header, signal) {
				return __asyncGenerator(this, arguments, function* parseResponseBody_1() {
					const reader = createEnvelopeReadableStream(body).getReader();
					if (foundStatus) {
						if (!(yield __await(reader.read())).done) throw "extra data for trailers-only";
						return yield __await(void 0);
					}
					let trailerReceived = false;
					for (;;) {
						const result = yield __await(reader.read());
						if (result.done) break;
						const { flags, data } = result.value;
						if ((flags & 128) === 128) {
							if (trailerReceived) throw "extra trailer";
							trailerReceived = true;
							const trailer = trailerParse(data);
							validateTrailer(trailer, header);
							trailer.forEach((value, key) => trailerTarget.set(key, value));
							continue;
						}
						if (trailerReceived) throw "extra message";
						yield yield __await(parse(data));
					}
					if ("throwIfAborted" in signal) signal.throwIfAborted();
					if (!trailerReceived) throw "missing trailer";
				});
			}
			async function createRequestBody(input) {
				if (method.methodKind != "server_streaming") throw "The fetch API does not support streaming request bodies";
				const r = await input[Symbol.asyncIterator]().next();
				if (r.done == true) throw "missing request message";
				return encodeEnvelope(0, serialize(r.value));
			}
			timeoutMs = timeoutMs === void 0 ? options.defaultTimeoutMs : timeoutMs <= 0 ? void 0 : timeoutMs;
			return runStreamingCall({
				interceptors: options.interceptors,
				signal,
				timeoutMs,
				req: {
					stream: true,
					service: method.parent,
					method,
					requestMethod: "POST",
					url: createMethodUrl(options.baseUrl, method),
					header: requestHeader(useBinaryFormat, timeoutMs, header, false),
					contextValues: contextValues !== null && contextValues !== void 0 ? contextValues : createContextValues(),
					message: input
				},
				next: async (req) => {
					var _a;
					const fRes = await ((_a = options.fetch) !== null && _a !== void 0 ? _a : globalThis.fetch)(req.url, Object.assign(Object.assign({}, fetchOptions), {
						method: req.requestMethod,
						headers: req.header,
						signal: req.signal,
						body: await createRequestBody(req.message)
					}));
					const { foundStatus, headerError } = validateResponse(fRes.status, fRes.headers);
					if (headerError != void 0) throw headerError;
					if (!fRes.body) throw "missing response body";
					const trailer = new Headers();
					return Object.assign(Object.assign({}, req), {
						header: fRes.headers,
						trailer,
						message: parseResponseBody(fRes.body, foundStatus, trailer, fRes.headers, req.signal)
					});
				}
			});
		}
	};
}
// src/readQueue.ts
var MAX_CONCURRENT_STORAGE_READS = 2;
function limitStorageReads(limit = MAX_CONCURRENT_STORAGE_READS) {
	let active = 0;
	const waiting = [];
	function acquire(signal) {
		return new Promise((resolve, reject) => {
			function abort() {
				const index = waiting.indexOf(start);
				if (index >= 0) waiting.splice(index, 1);
				reject(signal.reason || new DOMException("Request cancelled", "AbortError"));
			}
			function start() {
				signal.removeEventListener("abort", abort);
				active++;
				resolve(() => {
					active--;
					waiting.shift()?.();
				});
			}
			if (signal.aborted) {
				abort();
				return;
			}
			if (active < limit) start();
			else {
				waiting.push(start);
				signal.addEventListener("abort", abort, { once: true });
			}
		});
	}
	return (next) => async (request) => {
		if (request.stream || !/^(List|Get)/.test(request.method.name)) return next(request);
		const release = await acquire(request.signal);
		try {
			return await next(request);
		} finally {
			release();
		}
	};
}
createClient(Operations, createGrpcWebTransport({
	baseUrl: new URL(`${base}/`, location.origin).href,
	interceptors: [limitStorageReads()]
}));
RecordKind.UNSPECIFIED, RecordKind.CALL, RecordKind.SMS, RecordKind.INCOMING_SMS, RecordKind.DISPATCH;
var recordHref = (kind, id) => href(kind === RecordKind.CALL ? "calls" : kind === RecordKind.DISPATCH ? "dispatch" : "sms", id, kind === RecordKind.INCOMING_SMS ? { direction: "incoming" } : {});
function stateLabel(kind, state) {
	if (kind === RecordKind.INCOMING_SMS) return state === SmsState.FAILED ? "Rejected" : "Accepted";
	return label((kind === RecordKind.CALL ? CallState[state] : kind === RecordKind.DISPATCH ? DispatchState[state] : SmsState[state]) || "Unknown");
}
// src/IdentityLink.svelte
function IdentityLink($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { value, phones = [], subscribers = [], number = false } = $$props;
		let subscriber = derived(() => subscribers.find((s) => number ? s.phoneNumber.replace(/^\+/, "") === value.replace(/^\+/, "") : s.imsi === value || s.identity === value));
		let target = derived(() => number ? subscriber()?.imsi : value);
		let phone = derived(() => target() ? phones.find((p) => p.identityKind === IdentityKind.IMSI && p.identity === target()) ?? phones.find((p) => p.imsi === target()) : void 0);
		let text = derived(() => phone() ? phoneLabel(phone(), subscribers) : subscriber() ? [subscriber().name, subscriber().phoneNumber].filter(Boolean).join(" · ") : value || "Unknown");
		if (phone()) $$renderer.push(`<!--[0--><a${attr("href", href("phones", phone().id))}${attr("title", value)}>${escape_html(text())}</a>`);
		else if (subscriber()) $$renderer.push(`<!--[1--><a${attr("href", href("subscribers", subscriber().id))}${attr("title", value)}>${escape_html(text())}</a>`);
		else $$renderer.push(`<!--[-1--><span class="mono">${escape_html(text())}</span>`);
		$$renderer.push(`<!--]-->`);
	});
}
// node_modules/svelterust/src/runtime/kit.js
var HttpError = class {
	/** @param {number} status @param {App.Error | string | undefined} body */
	constructor(status, body) {
		this.status = status;
		this.body = typeof body === "string" ? { message: body } : body ?? { message: `Error: ${status}` };
	}
	toString() {
		return JSON.stringify(this.body);
	}
};
var Redirect = class {
	/** @param {number} status @param {string} location */
	constructor(status, location) {
		this.status = status;
		this.location = location;
	}
};
var ActionFailure = class {
	/** @param {number} status @param {any} data */
	constructor(status, data) {
		this.status = status;
		this.data = data;
	}
};
var ValidationError = class extends Error {
	/** @param {any[]} issues */
	constructor(issues) {
		super("Invalid form data");
		this.issues = issues;
	}
};
// node_modules/svelterust/src/runtime/server/context.js
/**
* One render phase runs at a time per engine, so a module-level value is safe.
*
* @typedef {{
*   page: {
*     url: URL,
*     params: Record<string, string>,
*     route: { id: string | null },
*     status: number,
*     error: App.Error | null,
*     data: Record<string, any>,
*     form: any,
*   },
*   env: Record<string, string>,
*   fetch: typeof fetch,
*   remote: Record<string, any>,
*   remote_form: { id: string, result: any } | null,
* }} ServerContext
*/
/** @type {ServerContext | null} */
var current = null;
/** @param {ServerContext | null} ctx */
function set_server_context(ctx) {
	current = ctx;
}
function server_context() {
	if (!current) throw new Error("Page state can only be read while a page renders");
	return current;
}
function render_fetch() {
	if (!current) throw new Error("fetch is only available while a page renders. In a load function, use the fetch it receives");
	return current.fetch;
}
// node_modules/svelterust/src/runtime/app/form-data.js
/**
* SvelteKit's field names: `n:` marks a number, `b:` a boolean, a trailing `[]` an array, and dots
* and brackets a nested path.
*/
var NUMBER_PREFIX = "n:";
var BOOLEAN_PREFIX = "b:";
var ARRAY_SUFFIX = "[]";
var FORBIDDEN_KEYS = /* @__PURE__ */ new Set([
	"__proto__",
	"constructor",
	"prototype"
]);
/**
* Limits empty array slots, because one field like `a[400000000]` would allocate all of them.
*/
var MAX_ARRAY_GAPS = 1e5;
var PATH_PATTERN = /^[a-zA-Z_$]\w*(\.[a-zA-Z_$]\w*|\[\d+\])*$/;
/** @param {string} name */
function parse_key(name) {
	/** @type {'number' | 'boolean' | null} */
	let type = null;
	if (name.startsWith(NUMBER_PREFIX)) {
		type = "number";
		name = name.slice(2);
	} else if (name.startsWith(BOOLEAN_PREFIX)) {
		type = "boolean";
		name = name.slice(2);
	}
	const is_array = name.endsWith(ARRAY_SUFFIX);
	if (is_array) name = name.slice(0, -2);
	return {
		name,
		type,
		is_array
	};
}
/** @param {'number' | 'boolean' | null} type @param {any} value @returns {any} */
function coerce(type, value) {
	if (Array.isArray(value)) return value.map((v) => coerce(type, v));
	if (type === "number") return value === "" ? void 0 : parseFloat(value);
	if (type === "boolean") return value === "on";
	return value;
}
/**
* @param {Record<string, any>} object
* @param {string[]} keys
* @param {any} value
* @param {{ gaps: number }} [budget] array slots that may still be left empty
*/
function deep_set(object, keys, value, budget) {
	/** @param {any} target @param {string} key */
	const claim = (target, key) => {
		if (!budget || !Array.isArray(target)) return;
		budget.gaps -= Math.max(0, Number(key) - target.length);
		if (budget.gaps < 0) throw new Error(`Form field array index ${key} is too large`);
	};
	let current = object;
	for (let i = 0; i < keys.length - 1; i++) {
		const key = keys[i];
		if (FORBIDDEN_KEYS.has(key)) throw new Error(`Invalid form field name: ${key}`);
		const is_array = /^\d+$/.test(keys[i + 1]);
		const inner = Object.hasOwn(current, key) ? current[key] : void 0;
		if (inner != null && is_array !== Array.isArray(inner)) throw new Error(`Form field ${keys[i + 1]} is used both as an array index and an object key`);
		claim(current, key);
		if (inner == null) current[key] = is_array ? [] : {};
		current = current[key];
	}
	const last = keys[keys.length - 1];
	if (FORBIDDEN_KEYS.has(last)) throw new Error(`Invalid form field name: ${last}`);
	claim(current, last);
	current[last] = value;
}
/**
* Names that start with `_` are skipped, as in SvelteKit.
*
* @param {Record<string, string | string[]>} fields
*/
function convert_form(fields) {
	/** @type {Record<string, any>} */
	const out = {};
	const budget = { gaps: MAX_ARRAY_GAPS };
	for (const [raw, value] of Object.entries(fields)) {
		if (raw.startsWith("_")) continue;
		const field = parse_key(raw);
		if (!PATH_PATTERN.test(field.name)) throw new Error(`Invalid form field name: ${field.name}`);
		const values = Array.isArray(value) ? value : [value];
		if (values.length > 1 && !field.is_array) throw new Error(`Form field ${field.name} was submitted ${values.length} times`);
		deep_set(out, field.name.split(/\.|\[|\]/).filter(Boolean), coerce(field.type, field.is_array ? values : values[0]), budget);
	}
	return out;
}
// node_modules/svelterust/src/runtime/transport.js
/** Must match `TRANSPORT_KEY` in the `svelterust` crate. */
var TRANSPORT_KEY = "__svelterust_transport";
/** @type {Record<string, { encode?: (value: any) => any, decode: (value: any) => any }>} */
var decoders = {};
/** @param {Record<string, any> | undefined} transport */
function set_transport(transport) {
	decoders = transport ?? {};
}
/**
* @param {any} value
* @returns {any}
*/
function decode(value) {
	if (Array.isArray(value)) return value.map(decode);
	if (value && typeof value === "object" && Object.getPrototypeOf(value) === Object.prototype) {
		if (typeof value[TRANSPORT_KEY] === "string" && "value" in value && Object.keys(value).length === 2) {
			const decoder = decoders[value[TRANSPORT_KEY]];
			if (!decoder) throw new Error(`No transport named "${value[TRANSPORT_KEY]}" in src/hooks.ts`);
			return decoder.decode(decode(value.value));
		}
		/** @type {Record<string, any>} */
		const out = {};
		for (const k of Object.keys(value)) out[k] = decode(value[k]);
		return out;
	}
	return value;
}
/**
* @param {any} value
* @returns {any}
*/
function encode(value) {
	for (const [name, transport] of Object.entries(decoders)) {
		const encoded = transport.encode?.(value);
		if (encoded) return {
			[TRANSPORT_KEY]: name,
			value: encode(encoded)
		};
	}
	if (Array.isArray(value)) return value.map(encode);
	if (value && typeof value === "object" && Object.getPrototypeOf(value) === Object.prototype) {
		/** @type {Record<string, any>} */
		const out = {};
		for (const k of Object.keys(value)) out[k] = encode(value[k]);
		return out;
	}
	return value;
}
/** @returns {Uses} */
function empty_uses() {
	return {
		dependencies: /* @__PURE__ */ new Set(),
		params: /* @__PURE__ */ new Set(),
		parent: false,
		route: false,
		url: false,
		search_params: /* @__PURE__ */ new Set()
	};
}
/**
* @param {URL} url
* @param {() => void} on_url
* @param {(name: string) => void} on_search_param
*/
function make_trackable(url, on_url, on_search_param) {
	const tracked = new URL(url);
	const search = tracked.searchParams;
	const tracked_search = new Proxy(search, { get(target, key) {
		const value = target[key];
		if (typeof value !== "function") {
			on_url();
			return value;
		}
		if (key === "get" || key === "getAll" || key === "has") return (name, ...rest) => {
			on_search_param(name);
			return value.call(target, name, ...rest);
		};
		return (...args) => {
			on_url();
			return value.apply(target, args);
		};
	} });
	return new Proxy(tracked, { get(target, key) {
		if (key === "searchParams") return tracked_search;
		if (key === "hash") throw new Error("url.hash is not available inside load, it is never sent to the server");
		on_url();
		const value = target[key];
		return typeof value === "function" ? value.bind(target) : value;
	} });
}
/**
* @param {{
*   load: Function,
*   url: URL,
*   params: Record<string, string>,
*   route: { id: string | null },
*   data: any,
*   parent: () => Promise<Record<string, any>>,
*   fetch: typeof fetch,
*   set_headers: (headers: Record<string, string>) => void,
*   uses: Uses,
* }} options
*/
async function run_universal_load({ load, url, params, route, data, parent, fetch, set_headers, uses }) {
	let tracking = true;
	const track = (fn) => {
		if (tracking) fn();
	};
	const event = {
		url: make_trackable(url, () => track(() => uses.url = true), (name) => track(() => uses.search_params.add(name))),
		params: new Proxy(params, { get(target, key) {
			if (typeof key === "string") track(() => uses.params.add(key));
			return target[key];
		} }),
		route: { get id() {
			track(() => uses.route = true);
			return route.id;
		} },
		data,
		fetch,
		setHeaders: set_headers,
		/** @param {...string} deps */
		depends(...deps) {
			for (const dep of deps) {
				const href = new URL(dep, url).href;
				uses.dependencies.add(href);
			}
		},
		parent() {
			track(() => uses.parent = true);
			return parent();
		},
		/** @template T @param {() => T} fn */
		untrack(fn) {
			tracking = false;
			try {
				return fn();
			} finally {
				tracking = true;
			}
		}
	};
	const result = await load.call(null, event);
	if (result != null && (typeof result !== "object" || Array.isArray(result))) throw new Error(`a load function must return an object or nothing, got ${Array.isArray(result) ? "an array" : typeof result}`);
	return result ?? null;
}
var STREAM_KEY = "__svelterust_stream";
/**
* @param {any} value
* @param {(id: number) => Promise<any>} promise_for
* @returns {any}
*/
function revive_streams(value, promise_for) {
	if (Array.isArray(value)) return value.map((v) => revive_streams(v, promise_for));
	if (value && typeof value === "object") {
		const keys = Object.keys(value);
		if (keys.length === 1 && keys[0] === "__svelterust_stream" && typeof value["__svelterust_stream"] === "number") return promise_for(value[STREAM_KEY]);
		/** @type {Record<string, any>} */
		const out = {};
		for (const k of keys) out[k] = revive_streams(value[k], promise_for);
		return out;
	}
	return value;
}
// src/Info.svelte
function Info($$renderer, $$props) {
	const id = props_id($$renderer);
	let { label, text } = $$props;
	let expanded = false;
	$$renderer.push(`<span class="inline-info"><button type="button" class="metric-info"${attr("aria-label", `About ${label}`)}${attr("aria-expanded", expanded)}${attr("aria-describedby", id)}><span aria-hidden="true">i</span></button><span${attr("id", id)} role="tooltip"${attr_class("info-text", void 0, { "opened": expanded })}>${escape_html(text)}</span></span>`);
}
// src/ActiveOperations.svelte
function ActiveOperations($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { run, revision, connected, phones, subscribers } = $$props;
		let calls = [];
		let groups = [];
		let sms = [];
		let callCount = 0n;
		let groupCount = 0n;
		let smsCount = 0n;
		CallState.QUEUED, CallState.PAGING, CallState.SETUP, CallState.RINGING, CallState.CLEARING, CallState.CAPTURING, CallState.CONNECTED;
		DispatchState.QUEUED, DispatchState.PAGING, DispatchState.GRANTED;
		SmsState.QUEUED, SmsState.PAGING, SmsState.SENDING, SmsState.WAITING_REPORT;
		$$renderer.push(`<section aria-label="Active operations">`);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> <div class="activity-grid"><section><h2>Active calls · ${escape_html(callCount.toString())}</h2><ul>`);
		const each_array = ensure_array_like(calls);
		if (each_array.length !== 0) {
			$$renderer.push("<!--[-->");
			for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
				let call = each_array[$$index];
				$$renderer.push(`<li><a${attr("href", recordHref(RecordKind.CALL, call.id))}>Call #${escape_html(call.id.toString())}</a> · `);
				IdentityLink($$renderer, {
					value: call.recipientImsi,
					phones,
					subscribers
				});
				$$renderer.push(`<!----> · ${escape_html(stateLabel(RecordKind.CALL, call.state))}<small>${escape_html(call.detail)}</small></li>`);
			}
		} else $$renderer.push(`<!--[!--><li>No active calls.</li>`);
		$$renderer.push(`<!--]--></ul><a${attr("href", href("calls"))}>Call history</a></section> <section><h2>Active PTT · ${escape_html(groupCount.toString())}</h2><ul>`);
		const each_array_1 = ensure_array_like(groups);
		if (each_array_1.length !== 0) {
			$$renderer.push("<!--[-->");
			for (let $$index_1 = 0, $$length = each_array_1.length; $$index_1 < $$length; $$index_1++) {
				let call = each_array_1[$$index_1];
				$$renderer.push(`<li><a${attr("href", recordHref(RecordKind.DISPATCH, call.id))}>PTT #${escape_html(call.id.toString())}</a> · <a${attr("href", href("talkgroups", call.groupId, { network: call.network }))}>Group ${escape_html(call.groupId)}</a> · ${escape_html(stateLabel(RecordKind.DISPATCH, call.state))}<small>${escape_html(call.detail)}</small></li>`);
			}
		} else $$renderer.push(`<!--[!--><li>No active group calls.</li>`);
		$$renderer.push(`<!--]--></ul><a${attr("href", href("dispatch"))}>PTT history and controls</a></section> <section><h2>Pending SMS · ${escape_html(smsCount.toString())}</h2><ul>`);
		const each_array_2 = ensure_array_like(sms);
		if (each_array_2.length !== 0) {
			$$renderer.push("<!--[-->");
			for (let $$index_2 = 0, $$length = each_array_2.length; $$index_2 < $$length; $$index_2++) {
				let message = each_array_2[$$index_2];
				$$renderer.push(`<li><a${attr("href", recordHref(RecordKind.SMS, message.id))}>SMS #${escape_html(message.id.toString())}</a> · `);
				IdentityLink($$renderer, {
					value: message.recipientImsi,
					phones,
					subscribers
				});
				$$renderer.push(`<!----> · ${escape_html(stateLabel(RecordKind.SMS, message.state))}<small>${escape_html(message.detail)}</small></li>`);
			}
		} else $$renderer.push(`<!--[!--><li>No pending SMS.</li>`);
		$$renderer.push(`<!--]--></ul><a${attr("href", href("sms"))}>SMS history</a></section></div> <p class="muted">Shows up to 15 records in each activity list. Open history for all matching records. Disconnected console data may be stale.</p></section>`);
	});
}
// src/metricHelp.ts
var metrics = {
	"CRC-19 valid": {
		label: "Access Bursts",
		help: "Random-access bursts that passed their CRC-19 integrity check during this run."
	},
	"Channel requests": { help: "Valid handset channel requests handled by the control channel during this run." },
	"Repeated assignments": { help: "Existing dedicated control-channel assignments repeated for a handset retry during this run." },
	"Refused assignments": { help: "Channel requests refused because no dedicated control channel was available during this run." },
	"Expired assignments": { help: "Dedicated control-channel assignments released after their hold timer expired during this run." },
	"Assignments": {
		label: "Dedicated channels assigned",
		help: "Dedicated control-channel assignments made in response to handset access requests during this run."
	},
	"Slots submitted": {
		label: "Downlink slots submitted",
		help: "Downlink slots submitted to the radio during this run. Submission does not confirm handset reception."
	},
	"Speech units queued": { help: "Encoded call speech units queued for transmission during this run." },
	"Speech units scheduled": { help: "Encoded call speech units placed in downlink slots during this run." },
	"Dispatch speech units queued": {
		label: "PTT speech units queued",
		help: "Encoded talkgroup speech units queued for transmission during this run."
	},
	"Dispatch speech units scheduled": {
		label: "PTT speech units scheduled",
		help: "Encoded talkgroup speech units placed in downlink slots during this run."
	}
};
function metricLabel(row) {
	return metrics[row.name]?.label || row.name;
}
function metricUnit(row) {
	return metrics[row.name]?.unit ?? row.unit;
}
function metricHelp(row) {
	const definition = metrics[row.name]?.help;
	if (definition) return definition + (row.unavailableReason ? ` Unavailable: ${row.unavailableReason.replace(/\.$/, "")}.` : "");
	if (row.unavailableReason) return row.unavailableReason;
	if (row.provenance.startsWith("configur")) return "Value from the YAML configuration. Changes take effect when the cell starts.";
	if ([
		"runtime",
		"receiver",
		"control",
		"service",
		"codec",
		"interconnect speech relay",
		"dispatch encoded speech relay"
	].includes(row.provenance)) return "";
	return row.provenance;
}
// src/Metrics.svelte
function Metrics($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { rows } = $$props;
		function value(row) {
			return row.number !== void 0 ? new Intl.NumberFormat("en-US", { maximumFractionDigits: 4 }).format(row.number) : row.text || "—";
		}
		$$renderer.push(`<dl class="metrics"><!--[-->`);
		const each_array = ensure_array_like(rows);
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let row = each_array[$$index];
			const help = metricHelp(row);
			$$renderer.push(`<div><dt>${escape_html(metricLabel(row))}`);
			if (help) {
				$$renderer.push("<!--[0-->");
				Info($$renderer, {
					label: metricLabel(row),
					text: help
				});
			} else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]--></dt> <dd${attr_class("", void 0, { "unavailable": !!row.unavailableReason })}>${escape_html(row.unavailableReason ? "Unavailable" : value(row))} `);
			if (!row.unavailableReason) $$renderer.push(`<!--[0--><small>${escape_html(metricUnit(row))}</small>`);
			else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]--></dd></div>`);
		}
		$$renderer.push(`<!--]--></dl>`);
	});
}
// src/MessageTable.svelte
function MessageTable($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { messages, phones = [], subscribers = [] } = $$props;
		const time = (n) => timestamp(n, true);
		$$renderer.push(`<div class="table-scroll"><table><thead><tr><th>Time</th><th>Direction / channel</th><th>Message</th><th>Phone</th></tr></thead><tbody>`);
		const each_array = ensure_array_like(messages);
		if (each_array.length !== 0) {
			$$renderer.push("<!--[-->");
			for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
				let m = each_array[$$index];
				$$renderer.push(`<tr><td class="mono">${escape_html(time(m.unixMs))}</td><td>${escape_html(Direction[m.direction])}<small>${escape_html(m.channel)}</small></td><td><a${attr("href", href("messages", m.id))}>${escape_html(m.name)}</a><small>#${escape_html(m.id.toString())} · slot ${escape_html(m.slotNumber)}</small></td><td>`);
				if (m.phoneId !== void 0) $$renderer.push(`<!--[0--><a${attr("href", href("phones", m.phoneId))}>${escape_html(phones.find((p) => p.id === m.phoneId) ? phoneLabel(phones.find((p) => p.id === m.phoneId), subscribers) : `Phone ${m.phoneId}`)}</a>`);
				else $$renderer.push(`<!--[-1--><span class="muted">Unassociated</span>`);
				$$renderer.push(`<!--]--></td></tr>`);
			}
		} else $$renderer.push(`<!--[!--><tr><td colspan="4" class="empty">No messages match this view.</td></tr>`);
		$$renderer.push(`<!--]--></tbody></table></div>`);
	});
}
// src/App.svelte
function App($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let snapshot = create(SnapshotSchema);
		let screen = "overview";
		let recordId = void 0;
		let connected = false;
		let connectionError = "";
		let subscribers = [];
		let phones = [];
		let registrations = [];
		let dispatchNetwork = "";
		derived(() => [...new Set(registrations.filter((r) => r.service === RegistrationService.DISPATCH && r.state === RegistrationState.REGISTERED).map((r) => r.network))]);
		derived(() => [...new Set(registrations.filter((r) => r.network === dispatchNetwork && r.service === RegistrationService.DISPATCH && r.state === RegistrationState.REGISTERED).flatMap((r) => r.groupIds))]);
		let messages = [];
		let phoneDetail = void 0;
		create(SubscriberSchema);
		let routeQuery = {};
		derived(() => Object.values(routeQuery).some(Boolean));
		const sections = [
			["overview", "Overview"],
			["channels", "Channels"],
			["phones", "Phones"],
			["subscribers", "Subscribers"],
			["sms", "SMS"],
			["calls", "Calls"],
			["dispatch", "PTT"],
			["hub-talkgroups", "Hub groups"],
			["events", "Events"],
			["messages", "Messages"]
		];
		const titles = {
			overview: "Overview",
			channels: "Channel pool",
			phones: "Phones",
			subscribers: "Subscribers",
			sms: "SMS delivery",
			calls: "Calls",
			dispatch: "PTT and talkgroups",
			events: "Events",
			messages: "L3 message log",
			sessions: "Session history",
			talkgroups: "Talkgroup",
			"hub-talkgroups": "Hub talkgroups"
		};
		derived(() => subscribers.find((s) => s.id === recordId));
		derived(() => phoneDetail);
		let title = derived(() => titles[screen] || "Overview");
		const metric = (rows, name) => rows.find((m) => m.name === name);
		const numeric = (rows, name) => metric(rows, name)?.number;
		const frequency = (name) => {
			const n = numeric(snapshot.cell, name);
			return n === void 0 ? "—" : (n / 1e6).toFixed(4);
		};
		let $$settled = true;
		let $$inner_renderer;
		function $$render_inner($$renderer) {
			head("1n46o8q", $$renderer, ($$renderer) => {
				$$renderer.title(($$renderer) => {
					$$renderer.push(`<title>DIMRS / ${escape_html(title())}</title>`);
				});
			});
			$$renderer.push(`<div class="shell"><header class="mast"><a class="markwrap"${attr("href", href("overview"))} aria-label="DIMRS overview"><div class="mark"><b>DIMRS</b></div><div class="sub">Base station console</div></a><div class="mast-graphic" aria-hidden="true"></div><div class="who"><strong>Cell ${escape_html(numeric(snapshot.cell, "Cell") ?? "—")}</strong><span>Carrier ${escape_html(numeric(snapshot.cell, "Carrier") ?? "—")} / color ${escape_html(numeric(snapshot.cell, "Color code") ?? "—")}</span></div></header> <nav class="nav" aria-label="Console sections"><!--[-->`);
			const each_array = ensure_array_like(sections);
			for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
				let [id, label] = each_array[$$index];
				$$renderer.push(`<a${attr("aria-current", screen === id ? "page" : void 0)}${attr("href", href(id))}${attr_class("", void 0, { "on": screen === id })}>${escape_html(label)}</a>`);
			}
			$$renderer.push(`<!--]--></nav> `);
			HealthStrip($$renderer, {
				snapshot,
				connected
			});
			$$renderer.push(`<!----> `);
			$$renderer.push(`<!--[0--><div class="connection-banner">${escape_html("Connecting to the cell…")} ${escape_html(connectionError)}</div>`);
			$$renderer.push(`<!--]--> `);
			$$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]--> `);
			$$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]--> `);
			{
				$$renderer.push(`<!--[0--><section class="hero"><div class="heroL"><div class="arcs" aria-hidden="true"></div><span class="eyebrow">Cell ${escape_html(numeric(snapshot.cell, "Cell") ?? "—")} / live operations</span><h1>${escape_html(snapshot.lifecycle === Lifecycle.RUNNING ? "ON AIR" : Lifecycle[snapshot.lifecycle] || "OFFLINE")}</h1><div class="pills"><span${attr_class("", void 0, { "live": connected })}>${escape_html("Disconnected")}</span><span>${escape_html(snapshot.slotsElapsed.toLocaleString())} slots</span><span>Slot ${escape_html(snapshot.slotNumber)}</span></div></div><div class="heroR"><div class="freq"><b>${escape_html(frequency("Downlink"))}</b><span>MHz downlink</span></div><div class="freq"><b>${escape_html(frequency("Uplink"))}</b><span>MHz uplink</span></div></div></section> <div class="overview-toolbar"><button class="primary"${attr("disabled", true, true)}>${escape_html(snapshot.lifecycle === Lifecycle.RUNNING ? "Stop cell" : "Start cell")}</button><span>Starts or stops the whole cell.</span></div> <div class="overview-activity">`);
				ActiveOperations($$renderer, {
					run: snapshot.runId,
					revision: snapshot.recordsRevision,
					connected,
					phones,
					subscribers
				});
				$$renderer.push(`<!----></div><div class="overview-band"><section class="wide"><h2>Latest L3 messages</h2><p class="muted">Received and transmitted PDUs.</p>`);
				MessageTable($$renderer, {
					messages,
					phones,
					subscribers
				});
				$$renderer.push(`<!----><a class="more"${attr("href", href("messages"))}>Open global journal →</a></section><section><h2>Channel pool</h2><div class="pool-count">${escape_html(snapshot.assignments.length)}<em>/${escape_html(numeric(snapshot.cell, "Pool capacity") ?? "—")}</em></div><p class="muted">Assigned dedicated channels</p><div class="pool-grid"><!--[-->`);
				const each_array_1 = ensure_array_like([
					1,
					2,
					3,
					4,
					5,
					7,
					8,
					9,
					10,
					11
				]);
				for (let $$index_1 = 0, $$length = each_array_1.length; $$index_1 < $$length; $$index_1++) {
					let offset = each_array_1[$$index_1];
					$$renderer.push(`<a${attr("href", href("channels"))}${attr_class("", void 0, { "used": snapshot.assignments.some((a) => a.offset === offset) })}>${escape_html(offset.toString().padStart(2, "0"))}</a>`);
				}
				$$renderer.push(`<!--]--></div><h2 class="spaced">Runtime</h2>`);
				Metrics($$renderer, { rows: snapshot.counters.slice(0, 5) });
				$$renderer.push(`<!----></section></div>`);
			}
			$$renderer.push(`<!--]--> <div class="statusbar"><span><i${attr_class("", void 0, { "online": connected })}></i>${escape_html("Disconnected")} · ${escape_html(Lifecycle[snapshot.lifecycle] || "Unknown")}</span><span>Dropped events ${escape_html(snapshot.droppedEvents.toString())}</span><span class="mono">${escape_html(snapshot.runId || "Awaiting runtime")}</span></div> <footer><div><a${attr("href", href("overview"))}>Overview</a><a${attr("href", href("events"))}>Events</a><a${attr("href", href("messages"))}>L3 journal</a></div><small>DIMRS · Network operations</small></footer></div>`);
		}
		do {
			$$settled = true;
			$$inner_renderer = $$renderer.copy();
			$$render_inner($$inner_renderer);
		} while (!$$settled);
		$$renderer.subsume($$inner_renderer);
	});
}
// src/routes/+layout.svelte
function _layout($$renderer, $$props) {
	let { children } = $$props;
	App($$renderer, {});
	$$renderer.push(`<!----> `);
	children($$renderer);
	$$renderer.push(`<!---->`);
}
/** @type {ClientPage} */
var page = {
	get url() {
		return server_context().page.url;
	},
	get params() {
		return server_context().page.params;
	},
	get route() {
		return server_context().page.route;
	},
	get status() {
		return server_context().page.status;
	},
	get error() {
		return server_context().page.error;
	},
	get data() {
		return server_context().page.data;
	},
	get form() {
		return server_context().page.form;
	},
	get state() {
		return {};
	}
};
// node_modules/svelterust/src/runtime/components/error.svelte
function Error$1($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		$$renderer.push(`<h1>${escape_html(page.status)}</h1> <p>${escape_html(page.error?.message)}</p>`);
	});
}
// src/routes/+page.svelte
function _page$21($$renderer) {}
// src/routes/calls/+page.svelte
function _page$20($$renderer) {}
// src/routes/calls/[id]/+page.svelte
function _page$19($$renderer) {}
// src/routes/channels/+page.svelte
function _page$18($$renderer) {}
// src/routes/dispatch/+page.svelte
function _page$17($$renderer) {}
// src/routes/dispatch/[id]/+page.svelte
function _page$16($$renderer) {}
// src/routes/events/+page.svelte
function _page$15($$renderer) {}
// src/routes/hub-talkgroups/+page.svelte
function _page$14($$renderer) {}
// src/routes/messages/+page.svelte
function _page$13($$renderer) {}
// src/routes/messages/[id]/+page.svelte
function _page$12($$renderer) {}
// src/routes/overview/+page.svelte
function _page$11($$renderer) {}
// src/routes/phones/+page.svelte
function _page$10($$renderer) {}
// src/routes/phones/[id]/+page.svelte
function _page$9($$renderer) {}
// src/routes/sessions/+page.svelte
function _page$8($$renderer) {}
// src/routes/sms/+page.svelte
function _page$7($$renderer) {}
// src/routes/sms/[id]/+page.svelte
function _page$6($$renderer) {}
// src/routes/subscribers/+page.svelte
function _page$5($$renderer) {}
// src/routes/subscribers/[id]/+page.svelte
function _page$4($$renderer) {}
// src/routes/subscribers/[id]/edit/+page.svelte
function _page$3($$renderer) {}
// src/routes/subscribers/[id]/remove/+page.svelte
function _page$2($$renderer) {}
// src/routes/subscribers/new/+page.svelte
function _page$1($$renderer) {}
// src/routes/talkgroups/[id]/+page.svelte
function _page($$renderer) {}
// node_modules/svelterust/src/runtime/components/root.svelte
function Root($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		/**
		* @type {{
		*   components: any[],
		*   data: Record<string, any>[],
		*   form: any,
		*   params: Record<string, string>,
		*   announce?: boolean,
		*   instances?: any[],
		*   on_mount?: () => void,
		*   on_error?: (error: unknown, reset: () => void) => void,
		* }}
		*/
		let { components, data, form, params, announce = false, instances = [], on_mount, on_error } = $$props;
		function level($$renderer, i) {
			const Component = components[i];
			if (i < components.length - 1) {
				$$renderer.push("<!--[0-->");
				if (Component) {
					$$renderer.push("<!--[-->");
					Component($$renderer, {
						data: data[i],
						params,
						children: ($$renderer) => {
							level($$renderer, i + 1);
						},
						$$slots: { default: true }
					});
					$$renderer.push("<!--]-->");
				} else {
					$$renderer.push("<!--[!-->");
					$$renderer.push("<!--]-->");
				}
			} else {
				$$renderer.push("<!--[-1-->");
				if (Component) {
					$$renderer.push("<!--[-->");
					Component($$renderer, {
						data: data[i],
						form,
						params
					});
					$$renderer.push("<!--]-->");
				} else {
					$$renderer.push("<!--[!-->");
					$$renderer.push("<!--]-->");
				}
			}
			$$renderer.push(`<!--]-->`);
		}
		$$renderer.push(`<!--[-->`);
		level($$renderer, 0);
		$$renderer.push(`<!--]-->`);
		$$renderer.push(` `);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]-->`);
	});
}
// node_modules/svelterust/src/kit/async-hooks.js
/** @typedef {Map<AsyncLocalStorage<any>, any> | undefined} Frame */
/** @type {any} */
var g = globalThis;
/** @type {() => Frame} */
var get_frame = g.__svelterust_get_async_context;
/** @type {(frame: Frame) => void} */
var set_frame = g.__svelterust_set_async_context;
/**
* @template T
* @param {Frame} frame
* @param {() => T} fn
*/
function run_in(frame, fn) {
	const previous = get_frame();
	set_frame(frame);
	try {
		return fn();
	} finally {
		set_frame(previous);
	}
}
/** @param {Function} fn */
function bind_to_current(fn) {
	const frame = get_frame();
	return function(...args) {
		return run_in(frame, () => fn.apply(this, args));
	};
}
for (const name of [
	"setTimeout",
	"setInterval",
	"setImmediate",
	"queueMicrotask"
]) {
	const original = g[name];
	if (typeof original !== "function") continue;
	g[name] = (callback, ...rest) => original(typeof callback === "function" ? bind_to_current(callback) : callback, ...rest);
}
/** @template T */
var AsyncLocalStorage = class {
	#enabled = true;
	/** @returns {T | undefined} */
	getStore() {
		return this.#enabled ? get_frame()?.get(this) : void 0;
	}
	/**
	* @template R
	* @param {T} store
	* @param {(...args: any[]) => R} fn
	* @param {...any} args
	* @returns {R}
	*/
	run(store, fn, ...args) {
		this.#enabled = true;
		const frame = new Map(get_frame());
		frame.set(this, store);
		return run_in(frame, () => fn(...args));
	}
	/**
	* @template R
	* @param {(...args: any[]) => R} fn
	* @param {...any} args
	* @returns {R}
	*/
	exit(fn, ...args) {
		const frame = new Map(get_frame());
		frame.delete(this);
		return run_in(frame, () => fn(...args));
	}
	/** @param {T} store */
	enterWith(store) {
		this.#enabled = true;
		const frame = new Map(get_frame());
		frame.set(this, store);
		set_frame(frame);
	}
	disable() {
		this.#enabled = false;
		const current = get_frame();
		if (current?.has(this)) {
			const frame = new Map(current);
			frame.delete(this);
			set_frame(frame);
		}
	}
	/**
	* @template {Function} F
	* @param {F} fn
	* @returns {F}
	*/
	static bind(fn) {
		return bind_to_current(fn);
	}
	static snapshot() {
		const frame = get_frame();
		return (fn, ...args) => run_in(frame, () => fn(...args));
	}
};
// node_modules/svelterust/src/runtime/server/fetch.js
/** @type {any} */
var host$1 = globalThis.__svelterust_host;
/**
* @param {number} request_id
* @param {URL} base_url
* @param {any[]} fetched
*/
function make_fetch(request_id, base_url, fetched) {
	/** @param {any} input @param {any} [init] */
	return async function fetch(input, init) {
		const request = new Request(input instanceof Request ? input : new URL(String(input), base_url).href, init);
		const req_bytes = request.method === "GET" || request.method === "HEAD" ? null : new Uint8Array(await request.arrayBuffer());
		const response = await host$1.fetch({
			request_id,
			url: request.url,
			method: request.method,
			headers: [...request.headers.entries()],
			body: req_bytes && req_bytes.length ? bytes_to_base64(req_bytes) : null,
			credentials: request.credentials
		});
		const bytes = base64_to_bytes(response.body);
		const res = new Response(bytes, {
			status: response.status,
			statusText: response.status_text,
			headers: response.headers
		});
		Object.defineProperty(res, "url", {
			value: request.url,
			configurable: true
		});
		if (response.inline) {
			const text = new TextDecoder().decode(bytes);
			fetched.push({
				url: request.url,
				method: request.method,
				body_hash: req_bytes && req_bytes.length ? hash(req_bytes) : null,
				response: {
					status: response.status,
					statusText: response.status_text,
					headers: response.inline_headers,
					body: text
				}
			});
		}
		return res;
	};
}
/**
* djb2. Must match `hash` in runtime/client/fetcher.js.
*
* @param {Uint8Array} bytes
*/
function hash(bytes) {
	let h = 5381;
	for (let i = 0; i < bytes.length; i++) h = (h << 5) + h + bytes[i] | 0;
	return (h >>> 0).toString(36);
}
// node_modules/svelterust/src/runtime/app/server.js
/** @type {any} */
var host = globalThis.__svelterust_host;
var REMOTE = Symbol("svelterust.remote");
/**
* @typedef {'query' | 'query_batch' | 'command' | 'form' | 'prerender'} Kind
* @typedef {{ kind: Kind, schema: any, fn: Function, id: string | null }} Definition
* @typedef {{
*   event: any,
*   refreshes: Record<string, any>,
*   cookies: string[],
*   headers: Record<string, string>,
* }} Call
*/
/** @type {AsyncLocalStorage<Call>} */
var storage = new AsyncLocalStorage();
/** @type {Map<string, Definition>} */
var registry = /* @__PURE__ */ new Map();
function remote_fetch() {
	return storage.getStore()?.event.fetch ?? null;
}
/**
* @param {Kind} kind
* @param {any[]} args `(fn)`, `(schema, fn)` or, for prerender, `(schema, fn, options)`
*/
function split_args(kind, args) {
	if (typeof args[0] === "function") return {
		schema: null,
		fn: args[0],
		options: args[1]
	};
	if (typeof args[1] !== "function") throw new Error(`${kind} needs a function, after its schema when it has one`);
	return {
		schema: args[0] === "unchecked" ? null : args[0],
		fn: args[1],
		options: args[2]
	};
}
/** @param {Kind} kind @param {any[]} args */
function define(kind, args) {
	const { schema, fn } = split_args(kind, args);
	/** @type {Definition} */
	const definition = {
		kind,
		schema,
		fn,
		id: null
	};
	/** @param {any} arg */
	const remote = (arg) => {
		if (kind === "form") throw new Error("A remote form is submitted by the browser, not called");
		return server_call(definition, arg);
	};
	Object.defineProperty(remote, REMOTE, { value: definition });
	return remote;
}
/** @param {any[]} args */
function query(...args) {
	return define("query", args);
}
/** @param {any[]} args */
query.batch = (...args) => define("query_batch", args);
/**
* Issues become a 400, as in SvelteKit.
*
* @param {any} schema
* @param {any} value
*/
async function validate(schema, value) {
	if (!schema) return { value };
	const result = await schema["~standard"].validate(value);
	if (!result.issues) return { value: result.value };
	return { issues: result.issues.map((i) => ({
		message: i.message,
		path: (i.path ?? []).map((p) => String(typeof p === "object" ? p.key : p))
	})) };
}
/** @param {any} value */
async function validated_arg(definition, value) {
	const out = await validate(definition.schema, value);
	if (out.issues) throw new HttpError(400, {
		message: "Invalid argument",
		issues: out.issues
	});
	return out.value;
}
/** @param {string} id @param {any} arg */
function key(id, arg) {
	return `${id}|${arg === void 0 ? "" : JSON.stringify(arg)}`;
}
/**
* `refresh` and `set` send the new value with the response.
*
* @param {Definition} definition
* @param {any} arg
*/
function server_call(definition, arg) {
	const run = async () => {
		const value = await validated_arg(definition, arg);
		if (definition.kind === "query_batch") return (await definition.fn([value]))(value, 0);
		return definition.fn(value);
	};
	const promise = run();
	promise.catch(() => {});
	const record = (value) => {
		const call = storage.getStore();
		if (!call || !definition.id) return;
		call.refreshes[key(definition.id, arg)] = encode(value);
	};
	return {
		then: (a, b) => promise.then(a, b),
		catch: (b) => promise.catch(b),
		finally: (f) => promise.finally(f),
		refresh: async () => record(await run()),
		set: (value) => record(value)
	};
}
/**
* The client stubs use `kinds`, which the build reads from the source, so a mismatch is an error.
*
* @param {string} prefix
* @param {Record<string, any>} module
* @param {Record<string, Kind>} kinds
*/
function register(prefix, module, kinds) {
	for (const [name, kind] of Object.entries(kinds)) {
		const definition = module[name]?.[REMOTE];
		if (!definition) throw new Error(`${prefix}.remote: ${name} must be a remote function from $app/server`);
		if (definition.kind !== kind) throw new Error(`${prefix}.remote: ${name} is a ${definition.kind}, but the build read it as a ${kind}. Declare it as \`export const ${name} = ${definition.kind.replace("_", ".")}(...)\``);
		definition.id = `${prefix}/${name}`;
		registry.set(definition.id, definition);
	}
	for (const [name, value] of Object.entries(module)) if (value?.[REMOTE] && !(name in kinds)) throw new Error(`${prefix}.remote: export ${name} must be declared as \`export const ${name} = ${value[REMOTE].kind.replace("_", ".")}(...)\``);
}
/**
* SvelteKit's defaults: `httpOnly`, `secure`, `sameSite: 'lax'` and a required `path`.
*
* @param {Record<string, string>} jar the request's cookies, including any set earlier in it
* @param {string[]} out serialized `set-cookie` values
* @param {boolean} secure_default
*/
function cookies(jar, out, secure_default) {
	/** @param {string} name @param {string} value @param {Record<string, any>} opts */
	const serialize = (name, value, opts) => {
		if (!opts?.path) throw new Error("cookies.set and cookies.delete need a path, as in SvelteKit");
		const o = {
			httpOnly: true,
			secure: secure_default,
			sameSite: "lax",
			...opts
		};
		let s = `${name}=${encodeURIComponent(value)}; Path=${o.path}`;
		if (o.domain) s += `; Domain=${o.domain}`;
		if (o.maxAge !== void 0) s += `; Max-Age=${Math.floor(o.maxAge)}`;
		if (o.expires) s += `; Expires=${new Date(o.expires).toUTCString()}`;
		if (o.httpOnly) s += "; HttpOnly";
		if (o.secure) s += "; Secure";
		if (o.sameSite) s += `; SameSite=${String(o.sameSite).replace(/^./, (c) => c.toUpperCase())}`;
		return s;
	};
	return {
		get: (name) => jar[name],
		getAll: () => Object.entries(jar).map(([name, value]) => ({
			name,
			value
		})),
		serialize,
		set(name, value, opts) {
			out.push(serialize(name, value, opts));
			jar[name] = value;
		},
		delete(name, opts) {
			out.push(serialize(name, "", {
				...opts,
				maxAge: 0
			}));
			delete jar[name];
		}
	};
}
/**
* @typedef {{
*   request_id: number,
*   id: string,
*   payload?: any,
*   fields?: Record<string, string | string[]>,
*   url: string,
*   method: string,
*   headers: [string, string][],
*   cookies: [string, string][],
*   secure_cookies: boolean,
*   client_address: string,
* }} RemoteInput
*/
/** @param {RemoteInput} input */
function make_event(input) {
	const url = new URL(input.url);
	/** @type {Call} */
	const call = {
		event: null,
		refreshes: {},
		cookies: [],
		headers: {}
	};
	call.event = {
		url,
		params: {},
		route: { id: null },
		get request() {
			return new Request(url, {
				method: input.method,
				headers: input.headers
			});
		},
		cookies: cookies(Object.fromEntries(input.cookies), call.cookies, input.secure_cookies),
		locals: {},
		platform: { rust: { 
		/** @param {string} name @param {any} [args] */
async call(name, args) {
			const out = JSON.parse(await host.rust_call(input.request_id, name, JSON.stringify(args ?? null)));
			if (out.error) throw new Error(out.error);
			return out.value;
		} } },
		fetch: make_fetch(input.request_id, url, []),
		getClientAddress: () => input.client_address,
		setHeaders(h) {
			for (const [name, value] of Object.entries(h)) {
				const lower = name.toLowerCase();
				if (lower === "set-cookie") throw new Error("Use cookies.set() to set cookies");
				if (lower in call.headers) throw new Error(`"${name}" header is already set`);
				call.headers[lower] = value;
			}
		},
		isDataRequest: false,
		isSubRequest: false,
		isRemoteRequest: true
	};
	return call;
}
/** @param {any} e */
function failure(e) {
	if (e instanceof Redirect) return {
		type: "redirect",
		status: e.status,
		location: e.location
	};
	if (e instanceof HttpError) return {
		type: "error",
		status: e.status,
		error: e.body
	};
	return {
		type: "unexpected",
		message: e instanceof Error ? e.message : String(e),
		stack: e instanceof Error ? e.stack ?? "" : ""
	};
}
/**
* `issue.email('Taken')` is an issue at `email`, and `issue('Wrong')` applies to the whole form.
*
* @param {string[]} path
* @returns {any}
*/
function issue_builder(path = []) {
	const make = (message) => ({
		message,
		path
	});
	return new Proxy(make, { get(target, prop) {
		if (typeof prop === "symbol") return void 0;
		return issue_builder([...path, prop]);
	} });
}
/** @param {any[]} issues */
function normalize_issues(issues) {
	return issues.map((i) => typeof i === "string" ? {
		message: i,
		path: []
	} : {
		message: i.message,
		path: (i.path ?? []).map(String)
	});
}
/** @param {RemoteInput} input */
async function call_remote(input) {
	const definition = registry.get(input.id);
	if (!definition) return {
		type: "error",
		status: 404,
		error: { message: `No remote function ${input.id}` }
	};
	const call = make_event(input);
	const finish = (outcome) => ({
		...outcome,
		refreshes: call.refreshes,
		cookies: call.cookies,
		headers: call.headers
	});
	return storage.run(call, async () => {
		try {
			if (definition.kind === "form") return finish(await run_form(definition, input.fields ?? {}));
			if (definition.kind === "query_batch") {
				if (!Array.isArray(input.payload)) return finish({
					type: "error",
					status: 400,
					error: { message: "A batch query takes an array of arguments" }
				});
				const args = input.payload;
				const values = [];
				for (const arg of args) values.push(await validated_arg(definition, arg));
				const pick = await definition.fn(values);
				const results = await Promise.all(values.map((v, i) => pick(v, i)));
				return finish({
					type: "result",
					result: encode(results)
				});
			}
			const value = await validated_arg(definition, "payload" in input ? input.payload : void 0);
			return finish({
				type: "result",
				result: encode(await definition.fn(value))
			});
		} catch (e) {
			return finish(failure(e));
		}
	});
}
/** @param {Definition} definition @param {Record<string, string | string[]>} fields */
async function run_form(definition, fields) {
	let data;
	try {
		data = convert_form(fields);
	} catch (e) {
		throw new HttpError(400, { message: e instanceof Error ? e.message : String(e) });
	}
	const input = data;
	if (definition.schema) {
		const out = await validate(definition.schema, data);
		if (out.issues) return {
			type: "result",
			result: {
				type: "invalid",
				status: 400,
				issues: out.issues
			},
			input
		};
		data = out.value;
	}
	try {
		const result = await definition.fn(data, issue_builder());
		if (result instanceof ActionFailure) return {
			type: "result",
			result: {
				type: "failure",
				status: result.status,
				data: encode(result.data)
			},
			input
		};
		return {
			type: "result",
			result: {
				type: "success",
				status: 200,
				data: encode(result)
			},
			input
		};
	} catch (e) {
		if (e instanceof ValidationError) return {
			type: "result",
			result: {
				type: "invalid",
				status: 400,
				issues: normalize_issues(e.issues)
			},
			input
		};
		throw e;
	}
}
// node_modules/svelterust/src/runtime/server/index.js
var configured_paths = {
	base: "",
	assets: ""
};
/** @param {string} assets */
var set_asset_root = (assets) => globalThis.__svelterust_assets_root = assets;
set_asset_root(configured_paths.assets);
/**
* @typedef {{ component: any, universal: Record<string, any> | null }} ServerNode
* @typedef {{
*   nodes: ServerNode[],
*   routes?: { id: string, pattern: string, params: any[] }[],
*   matchers: Record<string, { match: (param: string) => boolean }>,
*   hooks: Record<string, any>,
*   schemas?: Record<string, Record<string, any>>,
*   remotes?: { prefix: string, module: Record<string, any>, kinds: Record<string, any> }[],
* }} ServerManifest
*/
/** @type {ServerManifest} */
var manifest;
/** @param {ServerManifest} m */
function init(m) {
	manifest = m;
	set_transport(m.hooks.transport);
	for (const r of m.remotes ?? []) register(r.prefix, r.module, r.kinds);
	(m.routes ?? []).map((r) => ({
		id: r.id,
		pattern: new RegExp(r.pattern),
		params: r.params
	}));
	/** @type {Record<string, (param: string) => boolean>} */
	const matcher_fns = {};
	for (const [name, mod] of Object.entries(m.matchers ?? {})) matcher_fns[name] = mod.match;
}
var OPTION_KEYS = [
	"ssr",
	"csr",
	"prerender",
	"trailingSlash"
];
function node_options() {
	return manifest.nodes.map((node) => {
		/** @type {Record<string, any>} */
		const out = {};
		if (!node.universal) return out;
		for (const key of OPTION_KEYS) if (key in node.universal) out[key] = node.universal[key];
		if (typeof node.universal.load === "function") out.load = true;
		if ("entries" in node.universal) out.entries = true;
		return out;
	});
}
/** @param {[string, string]} args matcher name and parameter value */
function match_param([name, value]) {
	const matcher = manifest.matchers[name];
	if (!matcher) throw new Error(`Missing parameter matcher "${name}"`);
	return !!matcher.match(value);
}
/** @param {string} href */
async function reroute(href) {
	const fn = manifest.hooks.reroute;
	if (!fn) return null;
	const result = await fn({
		url: new URL(href),
		fetch: globalThis.fetch
	});
	return typeof result === "string" ? result : null;
}
/** @param {{ id: string, value: any }} input */
async function validate_remote({ id, value }) {
	const slash = id.lastIndexOf("/");
	const schema = manifest.schemas?.[id.slice(0, slash)]?.[id.slice(slash + 1)];
	if (!schema) return { value };
	const result = await schema["~standard"].validate(value);
	if (result.issues) return { issues: result.issues.map((i) => ({
		message: i.message,
		path: (i.path ?? []).map((p) => String(typeof p === "object" ? p.key : p))
	})) };
	return { value: result.value };
}
/** @param {number} index */
async function entries(index) {
	const fn = manifest.nodes[index]?.universal?.entries;
	return fn ? await fn() : [];
}
/**
* @typedef {{
*   request_id: number,
*   url: string,
*   route: { id: string | null },
*   params: Record<string, string>,
*   nodes: { index: number, server: { data: any } | null }[],
*   status: number,
*   error: App.Error | null,
*   form: any,
*   remote_form: { id: string, result: any } | null,
*   env: Record<string, string>,
*   paths?: { base: string, assets: string },
* }} RenderInput
*/
/** @param {RenderInput} input */
async function render(input) {
	const url = new URL(input.url);
	/** @type {any[]} */
	const fetched = [];
	/** @type {Record<string, string>} */
	const headers = {};
	const fetch = make_fetch(input.request_id, url, fetched);
	/** @type {Promise<Record<string, any> | null>[]} */
	const results = [];
	const set_headers = (h) => {
		for (const key of Object.keys(h)) {
			const lower = key.toLowerCase();
			if (lower === "set-cookie") throw new Error("Use cookies.set() in a Rust load to set cookies");
			if (lower in headers) throw new Error(`"${key}" header is already set`);
			headers[lower] = h[key];
		}
	};
	for (let i = 0; i < input.nodes.length; i++) {
		const entry = input.nodes[i];
		const node = manifest.nodes[entry.index];
		const server_data = decode(revive_streams(entry.server?.data ?? null, () => new Promise(() => {})));
		const load = node.universal?.load;
		if (!load) {
			results.push(Promise.resolve(server_data));
			continue;
		}
		const parent = async () => {
			/** @type {Record<string, any>} */
			const merged = {};
			for (let j = 0; j < i; j++) Object.assign(merged, await results[j]);
			return merged;
		};
		results.push(run_universal_load({
			load,
			url,
			params: input.params,
			route: input.route,
			data: server_data,
			parent,
			fetch,
			set_headers,
			uses: empty_uses()
		}));
	}
	/** @type {Record<string, any>[]} */
	const data = [];
	let merged = {};
	for (let i = 0; i < results.length; i++) {
		try {
			merged = {
				...merged,
				...await results[i] ?? {}
			};
		} catch (e) {
			for (const p of results.slice(i + 1)) p.catch(() => {});
			return load_failure(e, i);
		}
		data.push(merged);
	}
	const components = input.nodes.map((n) => manifest.nodes[n.index].component);
	const form = decode(input.form);
	const render_phase = async () => {
		/** @type {Record<string, any>} */
		const remote = {};
		const paths = input.paths ?? configured_paths;
		set_paths(paths);
		set_asset_root(paths.assets);
		set_server_context({
			fetch,
			remote,
			remote_form: input.remote_form ?? null,
			page: {
				url,
				params: input.params,
				route: input.route,
				status: input.status,
				error: input.error,
				data: data[data.length - 1] ?? {},
				form
			},
			env: input.env
		});
		try {
			const rendered = await render$1(Root, { props: {
				components,
				data,
				form,
				params: input.params
			} });
			return {
				type: "page",
				head: rendered.head,
				body: rendered.body,
				headers,
				fetched,
				remote
			};
		} catch (e) {
			return load_failure(e, input.nodes.length - 1, true);
		} finally {
			set_server_context(null);
			set_paths(configured_paths);
			set_asset_root(configured_paths.assets);
		}
	};
	const result = render_queue.then(render_phase);
	render_queue = result.then(() => {}, () => {});
	return result;
}
/** @type {Promise<void>} */
var render_queue = Promise.resolve();
/** Returns the `fetch` of the render or remote call in progress. */
/** @type {any} */ globalThis.fetch = (input, init) => (remote_fetch() ?? render_fetch())(input, init);
/** @param {any} e @param {number} position @param {boolean} [rendering] */
function load_failure(e, position, rendering = false) {
	if (e instanceof Redirect) return {
		type: "redirect",
		status: e.status,
		location: e.location
	};
	if (e instanceof HttpError) return {
		type: "error",
		status: e.status,
		error: e.body,
		position,
		unexpected: false,
		rendering
	};
	return {
		type: "error",
		status: 500,
		error: null,
		position,
		unexpected: true,
		rendering,
		message: e instanceof Error ? e.message : String(e),
		stack: e instanceof Error ? e.stack ?? "" : ""
	};
}
// \0virtual:svelterust/server-entry
init({
	nodes: [
		{
			component: _layout,
			universal: null
		},
		{
			component: Error$1,
			universal: null
		},
		{
			component: _page$21,
			universal: null
		},
		{
			component: _page$20,
			universal: null
		},
		{
			component: _page$19,
			universal: null
		},
		{
			component: _page$18,
			universal: null
		},
		{
			component: _page$17,
			universal: null
		},
		{
			component: _page$16,
			universal: null
		},
		{
			component: _page$15,
			universal: null
		},
		{
			component: _page$14,
			universal: null
		},
		{
			component: _page$13,
			universal: null
		},
		{
			component: _page$12,
			universal: null
		},
		{
			component: _page$11,
			universal: null
		},
		{
			component: _page$10,
			universal: null
		},
		{
			component: _page$9,
			universal: null
		},
		{
			component: _page$8,
			universal: null
		},
		{
			component: _page$7,
			universal: null
		},
		{
			component: _page$6,
			universal: null
		},
		{
			component: _page$5,
			universal: null
		},
		{
			component: _page$4,
			universal: null
		},
		{
			component: _page$3,
			universal: null
		},
		{
			component: _page$2,
			universal: null
		},
		{
			component: _page$1,
			universal: null
		},
		{
			component: _page,
			universal: null
		}
	],
	routes: [
		{
			"id": "/hub-talkgroups",
			"pattern": "^/hub-talkgroups/?$",
			"params": []
		},
		{
			"id": "/subscribers/new",
			"pattern": "^/subscribers/new/?$",
			"params": []
		},
		{
			"id": "/subscribers/[id]/remove",
			"pattern": "^/subscribers/([^/]+?)/remove/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/subscribers/[id]/edit",
			"pattern": "^/subscribers/([^/]+?)/edit/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/subscribers/[id]",
			"pattern": "^/subscribers/([^/]+?)/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/subscribers",
			"pattern": "^/subscribers/?$",
			"params": []
		},
		{
			"id": "/talkgroups/[id]",
			"pattern": "^/talkgroups/([^/]+?)/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/dispatch/[id]",
			"pattern": "^/dispatch/([^/]+?)/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/messages/[id]",
			"pattern": "^/messages/([^/]+?)/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/channels",
			"pattern": "^/channels/?$",
			"params": []
		},
		{
			"id": "/dispatch",
			"pattern": "^/dispatch/?$",
			"params": []
		},
		{
			"id": "/messages",
			"pattern": "^/messages/?$",
			"params": []
		},
		{
			"id": "/overview",
			"pattern": "^/overview/?$",
			"params": []
		},
		{
			"id": "/sessions",
			"pattern": "^/sessions/?$",
			"params": []
		},
		{
			"id": "/phones/[id]",
			"pattern": "^/phones/([^/]+?)/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/events",
			"pattern": "^/events/?$",
			"params": []
		},
		{
			"id": "/phones",
			"pattern": "^/phones/?$",
			"params": []
		},
		{
			"id": "/calls/[id]",
			"pattern": "^/calls/([^/]+?)/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/calls",
			"pattern": "^/calls/?$",
			"params": []
		},
		{
			"id": "/sms/[id]",
			"pattern": "^/sms/([^/]+?)/?$",
			"params": [{
				"name": "id",
				"matcher": null,
				"optional": false,
				"rest": false,
				"chained": false
			}]
		},
		{
			"id": "/sms",
			"pattern": "^/sms/?$",
			"params": []
		},
		{
			"id": "/",
			"pattern": "^/$",
			"params": []
		}
	],
	matchers: {},
	hooks: {},
	schemas: {},
	remotes: []
});
export { call_remote, entries, match_param, node_options, render, reroute, validate_remote };
