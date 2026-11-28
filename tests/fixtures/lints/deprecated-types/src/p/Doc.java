package p;

/**
 * Documented as deprecated only.
 *
 * @deprecated use {@link Object}
 */
public class Doc {
    /** @deprecated */
    public int field;

    /**
     * @deprecated
     */
    public void method() {
    }

    /** Mentions @deprecated in the middle. */
    public void notDeprecated() {
    }

    /**
     * @deprecated
     */
    @Deprecated
    public void both() {
    }
}
