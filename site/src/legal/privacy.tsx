// Entry for privacy/index.html. build.ts prerenders the same component into the HTML.
import "@fontsource-variable/inter/opsz.css";
import { PrivacyPolicy } from "./PrivacyPolicy";
import { mount } from "./mount";

mount(<PrivacyPolicy />);
