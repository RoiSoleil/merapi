import java.io.Serializable;
import java.util.function.Supplier;

class FirstUse implements Serializable {
    private static final long serialVersionUID = 1;

    FirstUse(FirstUse other) {
        this.assigned = null;
        other.selected = other.next.next;
        annotated = null;
        Supplier<Object> s = () -> inLambda;
        new Object() {
            Object copy = inAnonymous;
        };
        class Local {
            Object copy = FirstUse.this.inLocal;
        }
    }

    @SuppressWarnings("serial")
    void quiet() {
        usedInQuiet = null;
    }

    void quietVariable() {
        @SuppressWarnings("serial")
        Object o = usedInQuietVariable;
    }

    class Member {
        void use() {
            inMember = array[0];
        }
    }

    @SuppressWarnings("serial")
    class QuietMember {
        Object copy = inQuietMember;
    }

    static class Next {
        Next next;
    }

    Object assigned, selected, inLambda, inAnonymous, inLocal, inMember, usedInQuiet;
    Object usedInQuietVariable, inQuietMember, unused;
    Object[] array;
    Next next;
    @SuppressWarnings("serial")
    private final Object annotated;
}

class ImproperVersion implements Serializable {
    static long version() {
        return serialVersionUID;
    }

    static long serialVersionUID = 1;
}

class QuietVersion implements Serializable {
    static long version() {
        return serialVersionUID;
    }

    @SuppressWarnings("serial")
    static long serialVersionUID = 1;
}

class ImproperFields implements Serializable {
    private static final long serialVersionUID = 1;

    @SuppressWarnings("serial")
    static Object fields() {
        return serialPersistentFields;
    }

    static Object serialPersistentFields;
}
