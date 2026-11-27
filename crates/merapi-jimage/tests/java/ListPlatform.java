import com.sun.tools.javac.platform.JDKPlatformProvider;
import com.sun.tools.javac.platform.PlatformDescription;
import java.util.EnumSet;
import java.util.Set;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;
import javax.tools.StandardLocation;

public class ListPlatform {
    public static void main(String[] args) throws Exception {
        JDKPlatformProvider provider = new JDKPlatformProvider();
        StringBuilder supported = new StringBuilder("supported");
        for (String name : provider.getSupportedPlatformNames()) {
            supported.append(' ').append(name);
        }
        System.out.println(supported);
        Set<JavaFileObject.Kind> kinds = EnumSet.of(JavaFileObject.Kind.CLASS);
        for (String release : args) {
            PlatformDescription platform = provider.getPlatform(release, null);
            JavaFileManager fm = platform.getFileManager();
            System.out.println("release " + release);
            if (Integer.parseInt(release) >= 9) {
                for (Set<JavaFileManager.Location> locations : fm.listLocationsForModules(StandardLocation.SYSTEM_MODULES)) {
                    for (JavaFileManager.Location location : locations) {
                        String module = fm.inferModuleName(location);
                        System.out.println("module " + module);
                        if (!module.equals("java.base")) {
                            continue;
                        }
                        for (JavaFileObject file : fm.list(location, "", kinds, true)) {
                            System.out.println("class " + fm.inferBinaryName(location, file));
                        }
                    }
                }
            } else {
                for (JavaFileObject file : fm.list(StandardLocation.PLATFORM_CLASS_PATH, "", kinds, true)) {
                    System.out.println("class " + fm.inferBinaryName(StandardLocation.PLATFORM_CLASS_PATH, file));
                }
            }
            fm.close();
            platform.close();
        }
    }
}
