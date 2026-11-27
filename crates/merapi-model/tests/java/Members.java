import java.lang.classfile.Attributes;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.FieldModel;
import java.lang.classfile.MethodModel;
import java.lang.classfile.attribute.InnerClassInfo;
import java.lang.classfile.attribute.InnerClassesAttribute;
import java.net.URI;
import java.nio.file.FileSystem;
import java.nio.file.FileSystems;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

public class Members {
    public static void main(String[] args) throws Exception {
        FileSystem jrt = FileSystems.getFileSystem(URI.create("jrt:/"));
        for (String pkg : args) {
            Path dir = jrt.getPath("/modules/java.base/" + pkg);
            List<Path> files = new ArrayList<>();
            try (var stream = Files.list(dir)) {
                stream.filter(p -> p.toString().endsWith(".class")).forEach(files::add);
            }
            Collections.sort(files);
            for (Path file : files) {
                ClassModel cm = ClassFile.of().parse(Files.readAllBytes(file));
                String name = cm.thisClass().asInternalName();
                int flags = cm.flags().flagsMask();
                var inner = cm.findAttribute(Attributes.innerClasses());
                if (inner.isPresent()) {
                    for (InnerClassInfo info : inner.get().classes()) {
                        if (info.innerClass().asInternalName().equals(name)) {
                            flags = info.flagsMask();
                        }
                    }
                }
                String sig = cm.findAttribute(Attributes.signature())
                        .map(s -> s.signature().stringValue()).orElse("-");
                System.out.println("class " + name + " " + Integer.toHexString(flags) + " " + sig);
                for (FieldModel f : cm.fields()) {
                    String fs = f.findAttribute(Attributes.signature())
                            .map(s -> s.signature().stringValue()).orElse("-");
                    System.out.println("field " + name + " " + f.fieldName().stringValue() + " "
                            + f.fieldType().stringValue() + " " + Integer.toHexString(f.flags().flagsMask())
                            + " " + fs);
                }
                for (MethodModel m : cm.methods()) {
                    String ms = m.findAttribute(Attributes.signature())
                            .map(s -> s.signature().stringValue()).orElse("-");
                    System.out.println("method " + name + " " + m.methodName().stringValue() + " "
                            + m.methodType().stringValue() + " " + Integer.toHexString(m.flags().flagsMask())
                            + " " + ms);
                }
            }
        }
    }
}
