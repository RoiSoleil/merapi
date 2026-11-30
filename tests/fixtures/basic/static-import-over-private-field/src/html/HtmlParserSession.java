package html;

import static html.HtmlTag.*;

public class HtmlParserSession extends base.ParserSession {
    HtmlTag tag() {
        return TABLE;
    }

    public static void main(String[] args) {
        System.out.println(new HtmlParserSession().tag() + " " + new HtmlParserSession().own());
    }
}
