import java.io.Externalizable;
import java.io.IOException;
import java.io.ObjectInput;
import java.io.ObjectInputStream;
import java.io.ObjectOutput;
import java.io.ObjectOutputStream;
import java.io.ObjectStreamException;
import java.io.ObjectStreamField;
import java.io.Serializable;

class S implements Serializable {
    private static final long serialVersionUID = 1L;
    Object first;

    public void writeObject(ObjectOutputStream out) throws IOException {
    }

    private static void readObject(ObjectInputStream in, int extra) throws Exception {
    }

    private void readObjectNoData(int x) {
    }

    static Object writeReplace() throws ObjectStreamException {
        return null;
    }

    String readResolve() throws IOException {
        return null;
    }

    Object last;

    static class Wrong implements Serializable {
        private static final long serialVersionUID = 1L;
        private static final ObjectStreamField[] serialPersistentFields = null;

        private void writeObject(ObjectInputStream out) throws IOException {
        }

        private int readObject(ObjectInputStream in) throws IOException, ClassNotFoundException {
            return 0;
        }
    }

    static class Ext implements Externalizable {
        private static final long serialVersionUID = 1L;
        private static final ObjectStreamField[] serialPersistentFields = {};

        public Ext() {
        }

        private void writeObject(ObjectOutputStream out) throws IOException {
        }

        public void writeExternal(ObjectOutput out) {
        }

        public void readExternal(ObjectInput in) {
        }
    }

    static class Good implements Serializable {
        private static final long serialVersionUID = 1L;

        private void writeObject(ObjectOutputStream out) throws IOException {
        }

        private void readObject(ObjectInputStream in) throws IOException, ClassNotFoundException {
        }

        private Object writeReplace() throws ObjectStreamException {
            return this;
        }

        @SuppressWarnings("serial")
        public void readObjectNoData() {
        }
    }
}
