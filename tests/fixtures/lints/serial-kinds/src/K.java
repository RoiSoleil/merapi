import java.io.Externalizable;
import java.io.IOException;
import java.io.ObjectInput;
import java.io.ObjectInputStream;
import java.io.ObjectOutput;
import java.io.ObjectOutputStream;
import java.io.ObjectStreamException;
import java.io.ObjectStreamField;
import java.io.Serializable;

class K {
    enum E implements Serializable {
        A,
        B {
            private static final long serialVersionUID = 1L;

            Object writeReplace() {
                return null;
            }
        },
        @SuppressWarnings("serial")
        C {
            void readObjectNoData() {
            }
        };

        private static final long serialVersionUID = 2L;
        private static final ObjectStreamField[] serialPersistentFields = {};
        Object value;

        private void writeObject(ObjectOutputStream out) throws IOException {
        }

        private void readObject(ObjectInputStream in) {
        }

        @SuppressWarnings("serial")
        Object readResolve() {
            return this;
        }

        void other() {
        }
    }

    enum X implements Externalizable {
        A {
            public void readExternal(ObjectInput in) {
            }
        };

        public void writeExternal(ObjectOutput out) {
        }

        public void readExternal(ObjectInput in) {
        }

        public static void writeExternal(ObjectOutput out, int x) {
        }
    }

    record R(int x) implements Serializable {
        private static final long serialVersionUID = 1L;
        private static final ObjectStreamField[] serialPersistentFields = {};

        private void writeObject(ObjectOutputStream out) throws IOException {
        }

        private void readObjectNoData() {
        }

        private Object writeReplace() throws ObjectStreamException {
            return this;
        }

        static String readResolve(int x) throws Exception {
            return null;
        }
    }

    record S(int x) implements Serializable {
        static final int serialVersionUID = 1;
    }

    record T(int x) implements Serializable {
        static final long serialVersionUID = System.nanoTime();
    }

    record RX(int x) implements Externalizable {
        public void writeExternal(ObjectOutput out) {
        }

        public void readExternal(ObjectInput in) {
        }

        private void readObject(ObjectInputStream in) {
        }
    }

    interface I extends Serializable {
        long serialVersionUID = 1L;
        ObjectStreamField[] serialPersistentFields = {};

        void writeObject(ObjectOutputStream out);

        private void readObject(ObjectInputStream in) {
        }

        default void readObjectNoData() {
        }

        default Object writeReplace() {
            return null;
        }

        Object readResolve();

        @SuppressWarnings("serial")
        default Object other() {
            return null;
        }
    }

    interface J extends Serializable {
        int serialVersionUID = 1;

        @SuppressWarnings("serial")
        default Object readResolve() {
            return null;
        }
    }

    interface L extends Serializable {
        String serialVersionUID = String.valueOf(1);
    }

    interface N {
        default Object writeReplace() {
            return null;
        }
    }

    @SuppressWarnings("serial")
    interface Q extends Serializable {
        void writeObject(ObjectOutputStream out);
    }

    @interface A {
        long serialVersionUID = 1;
    }
}
