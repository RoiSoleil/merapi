import java.io.Externalizable;
import java.io.IOException;
import java.io.ObjectInput;
import java.io.ObjectOutput;
import java.io.ObjectStreamField;
import java.io.Serializable;
import java.util.ArrayList;
import java.util.List;
import java.util.Comparator;

class S implements Serializable {
    int count;
    String name;
    List<String> items;
    ArrayList<String> concrete;
    transient Object skipped;
    static Object shared;
    Object[] objects;
    Thread[][] threads;
    String[] strings;
    int[] ints;

    class InnerSerial implements Serializable {
        private static final long serialVersionUID = 1L;
    }

    static class Good implements Serializable {
        private static final long serialVersionUID = 42L;
    }

    static class BadSvuid implements Serializable {
        final long serialVersionUID = 1L;
    }

    static class IntSvuid implements Serializable {
        static final int serialVersionUID = 1;
    }

    static class NonConstSvuid implements Serializable {
        static final long serialVersionUID = System.nanoTime();
    }

    static class Persistent implements Serializable {
        private static final long serialVersionUID = 1L;
        static ObjectStreamField[] serialPersistentFields = {};
        Object ignored;
    }

    static class WrongPersistent implements Serializable {
        private static final long serialVersionUID = 1L;
        private static final Object[] serialPersistentFields = {};
    }

    static class Base {
        private Base() {
        }

        Base(int x) {
        }

        static class Derived extends Base implements Serializable {
            private static final long serialVersionUID = 1L;

            Derived() {
                super(1);
            }
        }
    }

    static class Ext implements Externalizable {
        Ext(int x) {
        }

        public void writeExternal(ObjectOutput out) throws IOException {
        }

        public void readExternal(ObjectInput in) throws IOException {
        }
    }

    @SuppressWarnings("serial")
    static class Quiet implements Serializable {
        Object field;
    }

    static class FieldQuiet implements Serializable {
        private static final long serialVersionUID = 1L;
        @SuppressWarnings("serial")
        Object field;
    }

    enum E implements Serializable {
        A;
        Object value;
    }

    record R(Object o) implements Serializable {
    }

    interface I extends Serializable {
    }

    Object anon = new Serializable() {
        Object inside;
    };

    static class Eq {
        public boolean equals(Object o) {
            return false;
        }
    }

    static class EqHash {
        public boolean equals(Object o) {
            return false;
        }

        public int hashCode() {
            return 0;
        }
    }

    static class EqInherits extends EqHash {
        public boolean equals(Object o) {
            return true;
        }
    }

    abstract static class EqAbstract {
        public boolean equals(Object o) {
            return false;
        }
    }

    static class EqOverload {
        public boolean equals(EqOverload o) {
            return false;
        }
    }

    @SuppressWarnings("overrides")
    static class EqQuiet {
        public boolean equals(Object o) {
            return false;
        }
    }

    Comparator<String> cmp = new Comparator<String>() {
        public int compare(String a, String b) {
            return 0;
        }

        public boolean equals(Object o) {
            return false;
        }
    };

    Object other = new Object() {
        public boolean equals(Object o) {
            return false;
        }
    };
}
