package p;

class BatikCase {
    static class AbstractSVGAnimatedLength {
        protected class BaseSVGLength {
            protected boolean valid = true;

            protected void revalidate() {
                valid = true;
            }
        }

        boolean run() {
            return true;
        }
    }

    static String name() {
        AbstractSVGAnimatedLength length = new AbstractSVGAnimatedLength() {
            class SVGTextLength extends BaseSVGLength {
                void reset() {
                    revalidate();
                    valid = false;
                }
            }

            @Override
            boolean run() {
                SVGTextLength text = new SVGTextLength();
                text.reset();
                return text.valid;
            }
        };
        return String.valueOf(length.run());
    }
}
