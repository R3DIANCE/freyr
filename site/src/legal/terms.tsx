// Entry for terms/index.html. build.ts prerenders the same component into the HTML.
import "@fontsource-variable/inter/opsz.css";
import { TermsOfService } from "./TermsOfService";
import { mount } from "./mount";

mount(<TermsOfService />);
