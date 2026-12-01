/** file header */
package p;

/** first */
/** second */
public class D {
    /** a */
    /** b */
    int field;

    int /** inside */ other = 1;

    /** method */
    public /** misplaced */ void m() {
        /** in body */
        int local = 0;
        /** before stmt */
        local++;
        /** local doc */
        int /** local dangling */ x = 2;
    }

    @SuppressWarnings("dangling-doc-comments")
    /** quiet */
    /** quiet two */
    void quiet() {
    }

    enum E {
        /** one */
        /** two */
        A,
        B
    }

    /** trailing at end of class */
}

/** orphan */
/** before second class */
class Second {
}
