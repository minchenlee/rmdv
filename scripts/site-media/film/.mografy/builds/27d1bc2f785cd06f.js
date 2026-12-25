globalThis[Symbol.for("mografy.captions")] = {};

// scenes/palettes.json
var palettes_default = { ONE_DARK: { bg: [40, 44, 52], surface: [33, 37, 43], surface_alt: [47, 52, 61], sidebar: [33, 37, 43], fg: [220, 223, 228], muted: [150, 156, 167], subtle: [100, 106, 117], accent: [229, 160, 107], accent_fg: [26, 18, 12], code_bg: [48, 51, 59], code_border: [255, 255, 255, 0.08], rule: [255, 255, 255, 0.07], selection: [229, 160, 107, 0.35], match_bg: [229, 192, 123, 0.45], match_current_bg: [229, 130, 50, 0.85], scroller: [255, 255, 255, 0], scroller_hover: [255, 255, 255, 0.22], indent_guide: [255, 255, 255, 0.06], tree_selected_bg: [229, 160, 107, 0.14], tree_selected_border: [229, 160, 107], syntax: { keyword: [198, 120, 221], type: [229, 192, 123], function: [97, 175, 239], string: [152, 195, 121], number: [209, 154, 102], comment: [92, 99, 112], operator: [86, 182, 194], constant: [209, 154, 102], variable: [224, 108, 117], punctuation: [171, 178, 191] } }, ONE_LIGHT: { bg: [250, 250, 250], surface: [255, 255, 255], surface_alt: [240, 240, 241], sidebar: [242, 242, 243], fg: [56, 58, 66], muted: [112, 116, 124], subtle: [160, 164, 172], accent: [217, 119, 87], accent_fg: [255, 255, 255], code_bg: [241, 241, 241], code_border: [0, 0, 0, 0.108], rule: [0, 0, 0, 0.08], selection: [217, 119, 87, 0.24], match_bg: [252, 207, 80, 0.65], match_current_bg: [252, 130, 30, 0.9], scroller: [0, 0, 0, 0], scroller_hover: [0, 0, 0, 0.3], indent_guide: [0, 0, 0, 0.08], tree_selected_bg: [217, 119, 87, 0.1], tree_selected_border: [217, 119, 87], syntax: { keyword: [166, 38, 164], type: [193, 132, 1], function: [64, 120, 242], string: [80, 161, 79], number: [152, 104, 1], comment: [160, 161, 167], operator: [1, 132, 188], constant: [152, 104, 1], variable: [228, 86, 73], punctuation: [56, 58, 66] } }, GITHUB_DARK: { bg: [13, 17, 23], surface: [22, 27, 34], surface_alt: [33, 38, 45], sidebar: [13, 17, 23], fg: [201, 209, 217], muted: [139, 148, 158], subtle: [110, 118, 129], accent: [253, 140, 115], accent_fg: [13, 17, 23], code_bg: [21, 25, 31], code_border: [255, 255, 255, 0.08], rule: [48, 54, 61], selection: [253, 140, 115, 0.35], match_bg: [187, 128, 9, 0.45], match_current_bg: [255, 140, 30, 0.85], scroller: [255, 255, 255, 0], scroller_hover: [255, 255, 255, 0.22], indent_guide: [33, 38, 45], tree_selected_bg: [253, 140, 115, 0.14], tree_selected_border: [253, 140, 115], syntax: { keyword: [255, 123, 114], type: [255, 166, 87], function: [210, 168, 255], string: [165, 214, 255], number: [121, 192, 255], comment: [139, 148, 158], operator: [255, 123, 114], constant: [121, 192, 255], variable: [255, 166, 87], punctuation: [201, 209, 217] } }, GITHUB_LIGHT: { bg: [255, 255, 255], surface: [246, 248, 250], surface_alt: [234, 238, 242], sidebar: [246, 248, 250], fg: [36, 41, 47], muted: [101, 109, 118], subtle: [140, 149, 159], accent: [188, 76, 0], accent_fg: [255, 255, 255], code_bg: [246, 246, 246], code_border: [208, 215, 222], rule: [208, 215, 222], selection: [188, 76, 0, 0.24], match_bg: [252, 207, 80, 0.65], match_current_bg: [252, 130, 30, 0.9], scroller: [0, 0, 0, 0], scroller_hover: [0, 0, 0, 0.3], indent_guide: [208, 215, 222], tree_selected_bg: [188, 76, 0, 0.1], tree_selected_border: [188, 76, 0], syntax: { keyword: [207, 34, 46], type: [149, 60, 0], function: [130, 80, 223], string: [10, 48, 105], number: [5, 80, 174], comment: [106, 115, 125], operator: [207, 34, 46], constant: [5, 80, 174], variable: [149, 60, 0], punctuation: [36, 41, 47] } }, SOLARIZED_DARK: { bg: [0, 43, 54], surface: [7, 54, 66], surface_alt: [20, 67, 79], sidebar: [0, 38, 48], fg: [147, 161, 161], muted: [101, 123, 131], subtle: [88, 110, 117], accent: [203, 75, 22], accent_fg: [253, 246, 227], code_bg: [9, 50, 61], code_border: [255, 255, 255, 0.08], rule: [255, 255, 255, 0.07], selection: [203, 75, 22, 0.35], match_bg: [181, 137, 0, 0.55], match_current_bg: [203, 75, 22, 0.9], scroller: [255, 255, 255, 0], scroller_hover: [255, 255, 255, 0.22], indent_guide: [255, 255, 255, 0.07], tree_selected_bg: [203, 75, 22, 0.14], tree_selected_border: [203, 75, 22], syntax: { keyword: [133, 153, 0], type: [181, 137, 0], function: [38, 139, 210], string: [42, 161, 152], number: [211, 54, 130], comment: [88, 110, 117], operator: [203, 75, 22], constant: [211, 54, 130], variable: [108, 113, 196], punctuation: [147, 161, 161] } }, SOLARIZED_LIGHT: { bg: [253, 246, 227], surface: [238, 232, 213], surface_alt: [228, 222, 203], sidebar: [245, 238, 219], fg: [88, 110, 117], muted: [101, 123, 131], subtle: [147, 161, 161], accent: [203, 75, 22], accent_fg: [253, 246, 227], code_bg: [244, 237, 219], code_border: [0, 0, 0, 0.108], rule: [0, 0, 0, 0.1], selection: [203, 75, 22, 0.24], match_bg: [181, 137, 0, 0.45], match_current_bg: [203, 75, 22, 0.85], scroller: [0, 0, 0, 0], scroller_hover: [0, 0, 0, 0.3], indent_guide: [0, 0, 0, 0.08], tree_selected_bg: [203, 75, 22, 0.1], tree_selected_border: [203, 75, 22], syntax: { keyword: [133, 153, 0], type: [181, 137, 0], function: [38, 139, 210], string: [42, 161, 152], number: [211, 54, 130], comment: [147, 161, 161], operator: [203, 75, 22], constant: [211, 54, 130], variable: [108, 113, 196], punctuation: [101, 123, 131] } }, GRUVBOX_DARK: { bg: [40, 40, 40], surface: [50, 48, 47], surface_alt: [60, 56, 54], sidebar: [32, 32, 32], fg: [235, 219, 178], muted: [168, 153, 132], subtle: [124, 111, 100], accent: [254, 128, 25], accent_fg: [29, 32, 33], code_bg: [48, 48, 48], code_border: [255, 255, 255, 0.08], rule: [255, 255, 255, 0.07], selection: [254, 128, 25, 0.35], match_bg: [250, 189, 47, 0.45], match_current_bg: [254, 128, 25, 0.85], scroller: [255, 255, 255, 0], scroller_hover: [255, 255, 255, 0.22], indent_guide: [255, 255, 255, 0.06], tree_selected_bg: [254, 128, 25, 0.14], tree_selected_border: [254, 128, 25], syntax: { keyword: [251, 73, 52], type: [250, 189, 47], function: [184, 187, 38], string: [184, 187, 38], number: [211, 134, 155], comment: [146, 131, 116], operator: [254, 128, 25], constant: [211, 134, 155], variable: [131, 165, 152], punctuation: [235, 219, 178] } }, NORD: { bg: [46, 52, 64], surface: [59, 66, 82], surface_alt: [67, 76, 94], sidebar: [40, 46, 57], fg: [216, 222, 233], muted: [136, 146, 168], subtle: [97, 110, 136], accent: [136, 192, 208], accent_fg: [46, 52, 64], code_bg: [53, 59, 71], code_border: [255, 255, 255, 0.08], rule: [255, 255, 255, 0.07], selection: [136, 192, 208, 0.35], match_bg: [235, 203, 139, 0.45], match_current_bg: [208, 135, 112, 0.85], scroller: [255, 255, 255, 0], scroller_hover: [255, 255, 255, 0.22], indent_guide: [255, 255, 255, 0.06], tree_selected_bg: [136, 192, 208, 0.14], tree_selected_border: [136, 192, 208], syntax: { keyword: [129, 161, 193], type: [143, 188, 187], function: [136, 192, 208], string: [163, 190, 140], number: [180, 142, 173], comment: [97, 110, 136], operator: [129, 161, 193], constant: [180, 142, 173], variable: [216, 222, 233], punctuation: [216, 222, 233] } }, DRACULA: { bg: [40, 42, 54], surface: [68, 71, 90], surface_alt: [80, 84, 105], sidebar: [33, 34, 44], fg: [248, 248, 242], muted: [149, 154, 184], subtle: [98, 114, 164], accent: [189, 147, 249], accent_fg: [40, 42, 54], code_bg: [48, 49, 61], code_border: [255, 255, 255, 0.08], rule: [255, 255, 255, 0.07], selection: [189, 147, 249, 0.35], match_bg: [241, 250, 140, 0.45], match_current_bg: [255, 184, 108, 0.85], scroller: [255, 255, 255, 0], scroller_hover: [255, 255, 255, 0.22], indent_guide: [255, 255, 255, 0.06], tree_selected_bg: [189, 147, 249, 0.14], tree_selected_border: [189, 147, 249], syntax: { keyword: [255, 121, 198], type: [139, 233, 253], function: [80, 250, 123], string: [241, 250, 140], number: [189, 147, 249], comment: [98, 114, 164], operator: [255, 121, 198], constant: [189, 147, 249], variable: [248, 248, 242], punctuation: [248, 248, 242] } }, TOKYO_NIGHT: { bg: [36, 40, 59], surface: [41, 46, 66], surface_alt: [52, 59, 88], sidebar: [31, 35, 53], fg: [192, 202, 245], muted: [154, 165, 206], subtle: [86, 95, 137], accent: [122, 162, 247], accent_fg: [36, 40, 59], code_bg: [44, 48, 66], code_border: [255, 255, 255, 0.08], rule: [255, 255, 255, 0.07], selection: [122, 162, 247, 0.35], match_bg: [224, 175, 104, 0.45], match_current_bg: [255, 158, 100, 0.85], scroller: [255, 255, 255, 0], scroller_hover: [255, 255, 255, 0.22], indent_guide: [255, 255, 255, 0.06], tree_selected_bg: [122, 162, 247, 0.14], tree_selected_border: [122, 162, 247], syntax: { keyword: [187, 154, 247], type: [42, 195, 222], function: [122, 162, 247], string: [158, 206, 106], number: [255, 158, 100], comment: [86, 95, 137], operator: [137, 221, 255], constant: [255, 158, 100], variable: [192, 202, 245], punctuation: [169, 177, 214] } }, MAC_LIGHT: { bg: [255, 255, 255], surface: [255, 255, 255], surface_alt: [240, 240, 243], sidebar: [243, 243, 246], fg: [38, 38, 38], muted: [108, 108, 112], subtle: [154, 154, 160], accent: [0, 122, 255], accent_fg: [255, 255, 255], code_bg: [246, 246, 246], code_border: [0, 0, 0, 0.108], rule: [0, 0, 0, 0.1], selection: [0, 122, 255, 0.24], match_bg: [255, 214, 10, 0.55], match_current_bg: [255, 149, 0, 0.85], scroller: [0, 0, 0, 0], scroller_hover: [0, 0, 0, 0.3], indent_guide: [0, 0, 0, 0.08], tree_selected_bg: [0, 122, 255, 0.1], tree_selected_border: [0, 122, 255], syntax: { keyword: [155, 35, 147], type: [57, 0, 160], function: [50, 109, 116], string: [196, 26, 22], number: [28, 0, 207], comment: [93, 108, 121], operator: [38, 38, 38], constant: [28, 0, 207], variable: [15, 104, 160], punctuation: [38, 38, 38] } }, MAC_DARK: { bg: [30, 30, 30], surface: [36, 36, 38], surface_alt: [50, 50, 52], sidebar: [40, 40, 42], fg: [221, 221, 221], muted: [154, 154, 160], subtle: [110, 110, 115], accent: [10, 132, 255], accent_fg: [255, 255, 255], code_bg: [38, 38, 38], code_border: [255, 255, 255, 0.08], rule: [255, 255, 255, 0.1], selection: [10, 132, 255, 0.35], match_bg: [255, 214, 10, 0.4], match_current_bg: [255, 159, 10, 0.85], scroller: [255, 255, 255, 0], scroller_hover: [255, 255, 255, 0.22], indent_guide: [255, 255, 255, 0.07], tree_selected_bg: [10, 132, 255, 0.18], tree_selected_border: [10, 132, 255], syntax: { keyword: [252, 95, 163], type: [208, 168, 255], function: [103, 183, 164], string: [252, 106, 93], number: [208, 191, 105], comment: [127, 140, 152], operator: [221, 221, 221], constant: [208, 191, 105], variable: [65, 161, 192], punctuation: [221, 221, 221] } } };

// scenes/palettes16.json
var palettes16_default = { "atelier-forest": { bg: [27, 25, 24], surface: [44, 36, 33], surface_alt: [104, 97, 94], sidebar: [23, 21, 21], fg: [168, 161, 159], muted: [156, 148, 145], subtle: [118, 110, 107], accent: [64, 126, 231], code_bg: [44, 36, 33], code_border: [118, 110, 107, 0.4], rule: [118, 110, 107, 0.4], accent_fg: [27, 25, 24], syntax: { keyword: [102, 102, 234], type: [195, 132, 24], function: [64, 126, 231], string: [123, 151, 38], number: [223, 83, 32], comment: [118, 110, 107], operator: [61, 151, 184], constant: [223, 83, 32], variable: [242, 44, 64], punctuation: [168, 161, 159] }, name: "Atelier Forest", dark: true }, "atelier-sulphurpool": { bg: [32, 39, 70], surface: [41, 50, 86], surface_alt: [94, 102, 135], sidebar: [28, 34, 60], fg: [151, 157, 180], muted: [155, 159, 178], subtle: [107, 115, 148], accent: [61, 143, 209], code_bg: [41, 50, 86], code_border: [107, 115, 148, 0.4], rule: [107, 115, 148, 0.4], accent_fg: [32, 39, 70], syntax: { keyword: [102, 121, 204], type: [192, 139, 48], function: [61, 143, 209], string: [172, 151, 57], number: [199, 107, 41], comment: [122, 129, 159], operator: [34, 162, 201], constant: [199, 107, 41], variable: [201, 73, 34], punctuation: [151, 157, 180] }, name: "Atelier Sulphurpool", dark: true }, "ayu-dark": { bg: [11, 14, 20], surface: [19, 23, 33], surface_alt: [32, 34, 41], sidebar: [9, 12, 17], fg: [230, 225, 207], muted: [191, 189, 182], subtle: [62, 75, 89], accent: [89, 194, 255], code_bg: [19, 23, 33], code_border: [62, 75, 89, 0.4], rule: [62, 75, 89, 0.4], accent_fg: [11, 14, 20], syntax: { keyword: [210, 166, 255], type: [255, 180, 84], function: [89, 194, 255], string: [170, 217, 76], number: [255, 143, 64], comment: [91, 102, 114], operator: [149, 230, 203], constant: [255, 143, 64], variable: [240, 113, 120], punctuation: [230, 225, 207] }, name: "Ayu Dark", dark: true }, "ayu-mirage": { bg: [31, 36, 48], surface: [36, 41, 54], surface_alt: [50, 56, 68], sidebar: [27, 31, 41], fg: [204, 202, 194], muted: [141, 149, 163], subtle: [83, 89, 97], accent: [115, 208, 255], code_bg: [36, 41, 54], code_border: [74, 80, 89, 0.4], rule: [74, 80, 89, 0.4], accent_fg: [31, 36, 48], syntax: { keyword: [212, 191, 255], type: [255, 209, 115], function: [115, 208, 255], string: [213, 255, 128], number: [255, 173, 102], comment: [110, 115, 122], operator: [149, 230, 203], constant: [255, 173, 102], variable: [242, 135, 121], punctuation: [204, 202, 194] }, name: "Ayu Mirage", dark: true }, "catppuccin-frappe": { bg: [48, 52, 70], surface: [41, 44, 60], surface_alt: [65, 69, 89], sidebar: [41, 45, 60], fg: [198, 208, 245], muted: [153, 157, 172], subtle: [98, 104, 124], accent: [140, 170, 238], code_bg: [41, 44, 60], code_border: [81, 87, 109, 0.4], rule: [81, 87, 109, 0.4], accent_fg: [48, 52, 70], syntax: { keyword: [202, 158, 230], type: [229, 200, 144], function: [140, 170, 238], string: [166, 209, 137], number: [239, 159, 118], comment: [116, 121, 138], operator: [129, 200, 190], constant: [239, 159, 118], variable: [231, 130, 132], punctuation: [198, 208, 245] }, name: "Catppuccin Frappe", dark: true }, "catppuccin-latte": { bg: [239, 241, 245], surface: [230, 233, 239], surface_alt: [204, 208, 218], sidebar: [231, 233, 236], fg: [76, 79, 105], muted: [95, 97, 104], subtle: [160, 163, 173], accent: [30, 102, 245], code_bg: [230, 233, 239], code_border: [188, 192, 204, 0.4], rule: [188, 192, 204, 0.4], accent_fg: [239, 241, 245], syntax: { keyword: [136, 57, 239], type: [223, 142, 29], function: [30, 102, 245], string: [64, 160, 43], number: [254, 100, 11], comment: [122, 125, 133], operator: [23, 146, 153], constant: [254, 100, 11], variable: [210, 15, 57], punctuation: [76, 79, 105] }, name: "Catppuccin Latte", dark: false }, "catppuccin-macchiato": { bg: [36, 39, 58], surface: [30, 32, 48], surface_alt: [54, 58, 79], sidebar: [31, 34, 50], fg: [202, 211, 245], muted: [140, 144, 160], subtle: [82, 86, 108], accent: [138, 173, 244], code_bg: [30, 32, 48], code_border: [73, 77, 100, 0.4], rule: [73, 77, 100, 0.4], accent_fg: [36, 39, 58], syntax: { keyword: [198, 160, 246], type: [238, 212, 159], function: [138, 173, 244], string: [166, 218, 149], number: [245, 169, 127], comment: [109, 113, 131], operator: [139, 213, 202], constant: [245, 169, 127], variable: [237, 135, 150], punctuation: [202, 211, 245] }, name: "Catppuccin Macchiato", dark: true }, "catppuccin-mocha": { bg: [30, 30, 46], surface: [24, 24, 37], surface_alt: [49, 50, 68], sidebar: [26, 26, 40], fg: [205, 214, 244], muted: [138, 140, 155], subtle: [78, 80, 98], accent: [137, 180, 250], code_bg: [24, 24, 37], code_border: [69, 71, 90, 0.4], rule: [69, 71, 90, 0.4], accent_fg: [30, 30, 46], syntax: { keyword: [203, 166, 247], type: [249, 226, 175], function: [137, 180, 250], string: [166, 227, 161], number: [250, 179, 135], comment: [106, 108, 123], operator: [148, 226, 213], constant: [250, 179, 135], variable: [243, 139, 168], punctuation: [205, 214, 244] }, name: "Catppuccin Mocha", dark: true }, "everforest-dark-hard": { bg: [39, 46, 51], surface: [46, 56, 60], surface_alt: [65, 75, 80], sidebar: [34, 40, 44], fg: [211, 198, 170], muted: [157, 169, 160], subtle: [133, 146, 137], accent: [127, 187, 179], code_bg: [46, 56, 60], code_border: [133, 146, 137, 0.4], rule: [133, 146, 137, 0.4], accent_fg: [39, 46, 51], syntax: { keyword: [214, 153, 182], type: [219, 188, 127], function: [127, 187, 179], string: [167, 192, 128], number: [230, 152, 117], comment: [133, 146, 137], operator: [131, 192, 146], constant: [230, 152, 117], variable: [230, 126, 128], punctuation: [211, 198, 170] }, name: "Everforest Dark Hard", dark: true }, "gruvbox-material-dark-medium": { bg: [41, 40, 40], surface: [50, 48, 47], surface_alt: [80, 73, 69], sidebar: [35, 34, 34], fg: [221, 199, 161], muted: [189, 174, 147], subtle: [102, 92, 84], accent: [125, 174, 163], code_bg: [50, 48, 47], code_border: [102, 92, 84, 0.4], rule: [102, 92, 84, 0.4], accent_fg: [41, 40, 40], syntax: { keyword: [211, 134, 155], type: [216, 166, 87], function: [125, 174, 163], string: [169, 182, 101], number: [231, 138, 78], comment: [133, 125, 118], operator: [137, 180, 130], constant: [231, 138, 78], variable: [234, 105, 98], punctuation: [221, 199, 161] }, name: "Gruvbox Material Dark, Medium", dark: true }, "gruvbox-material-light-medium": { bg: [251, 241, 199], surface: [242, 229, 188], surface_alt: [213, 196, 161], sidebar: [242, 233, 192], fg: [101, 71, 53], muted: [102, 92, 84], subtle: [170, 157, 132], accent: [69, 112, 122], code_bg: [242, 229, 188], code_border: [189, 174, 147, 0.4], rule: [189, 174, 147, 0.4], accent_fg: [251, 241, 199], syntax: { keyword: [148, 94, 128], type: [180, 113, 9], function: [69, 112, 122], string: [108, 120, 46], number: [195, 94, 10], comment: [132, 122, 103], operator: [76, 122, 93], constant: [195, 94, 10], variable: [193, 74, 74], punctuation: [101, 71, 53] }, name: "Gruvbox Material Light, Medium", dark: false }, "horizon-dark": { bg: [28, 30, 38], surface: [35, 37, 48], surface_alt: [46, 48, 62], sidebar: [24, 26, 33], fg: [203, 206, 208], muted: [157, 160, 162], subtle: [111, 111, 112], accent: [223, 82, 115], code_bg: [35, 37, 48], code_border: [111, 111, 112, 0.4], rule: [111, 111, 112, 0.4], accent_fg: [28, 30, 38], syntax: { keyword: [176, 114, 209], type: [239, 185, 147], function: [223, 82, 115], string: [239, 175, 142], number: [229, 141, 125], comment: [111, 111, 112], operator: [36, 168, 180], constant: [229, 141, 125], variable: [233, 60, 88], punctuation: [203, 206, 208] }, name: "Horizon Dark", dark: true }, "material-darker": { bg: [33, 33, 33], surface: [48, 48, 48], surface_alt: [53, 53, 53], sidebar: [28, 28, 28], fg: [238, 255, 255], muted: [178, 204, 214], subtle: [101, 101, 101], accent: [130, 170, 255], code_bg: [48, 48, 48], code_border: [74, 74, 74, 0.4], rule: [74, 74, 74, 0.4], accent_fg: [33, 33, 33], syntax: { keyword: [199, 146, 234], type: [255, 203, 107], function: [130, 170, 255], string: [195, 232, 141], number: [247, 140, 108], comment: [128, 128, 128], operator: [137, 221, 255], constant: [247, 140, 108], variable: [240, 113, 120], punctuation: [238, 255, 255] }, name: "Material Darker", dark: true }, "material-palenight": { bg: [41, 45, 62], surface: [68, 66, 103], surface_alt: [50, 55, 77], sidebar: [35, 39, 53], fg: [176, 182, 216], muted: [171, 182, 200], subtle: [111, 117, 154], accent: [130, 170, 255], code_bg: [68, 66, 103], code_border: [103, 110, 149, 0.4], rule: [103, 110, 149, 0.4], accent_fg: [41, 45, 62], syntax: { keyword: [199, 146, 234], type: [255, 203, 107], function: [130, 170, 255], string: [195, 232, 141], number: [247, 140, 108], comment: [141, 146, 176], operator: [137, 221, 255], constant: [247, 140, 108], variable: [240, 113, 120], punctuation: [149, 157, 203] }, name: "Material Palenight", dark: true }, monokai: { bg: [39, 40, 34], surface: [56, 56, 48], surface_alt: [73, 72, 62], sidebar: [34, 34, 29], fg: [248, 248, 242], muted: [170, 164, 139], subtle: [117, 113, 94], accent: [102, 217, 239], code_bg: [56, 56, 48], code_border: [117, 113, 94, 0.4], rule: [117, 113, 94, 0.4], accent_fg: [39, 40, 34], syntax: { keyword: [174, 129, 255], type: [244, 191, 117], function: [102, 217, 239], string: [166, 226, 46], number: [253, 151, 31], comment: [138, 134, 118], operator: [161, 239, 228], constant: [253, 151, 31], variable: [249, 38, 114], punctuation: [248, 248, 242] }, name: "Monokai", dark: true }, oceanicnext: { bg: [27, 43, 52], surface: [52, 61, 70], surface_alt: [79, 91, 102], sidebar: [23, 37, 45], fg: [192, 197, 206], muted: [167, 173, 186], subtle: [101, 115, 126], accent: [102, 153, 204], code_bg: [52, 61, 70], code_border: [101, 115, 126, 0.4], rule: [101, 115, 126, 0.4], accent_fg: [27, 43, 52], syntax: { keyword: [197, 148, 197], type: [250, 200, 99], function: [102, 153, 204], string: [153, 199, 148], number: [249, 145, 87], comment: [124, 136, 145], operator: [95, 179, 179], constant: [249, 145, 87], variable: [236, 95, 103], punctuation: [192, 197, 206] }, name: "OceanicNext", dark: true }, "papercolor-dark": { bg: [28, 28, 28], surface: [54, 54, 54], surface_alt: [66, 66, 66], sidebar: [24, 24, 24], fg: [158, 158, 158], muted: [160, 160, 160], subtle: [105, 105, 105], accent: [95, 175, 215], code_bg: [54, 54, 54], code_border: [88, 88, 88, 0.4], rule: [88, 88, 88, 0.4], accent_fg: [28, 28, 28], syntax: { keyword: [175, 135, 215], type: [255, 175, 0], function: [95, 175, 215], string: [95, 175, 95], number: [215, 175, 95], comment: [130, 130, 130], operator: [0, 175, 175], constant: [215, 175, 95], variable: [255, 95, 175], punctuation: [158, 158, 158] }, name: "PaperColor Dark", dark: true }, "papercolor-light": { bg: [238, 238, 238], surface: [196, 196, 196], surface_alt: [158, 158, 158], sidebar: [230, 230, 230], fg: [80, 80, 80], muted: [80, 80, 80], subtle: [133, 133, 133], accent: [0, 95, 135], code_bg: [196, 196, 196], code_border: [133, 133, 133, 0.4], rule: [133, 133, 133, 0.4], accent_fg: [238, 238, 238], syntax: { keyword: [135, 0, 175], type: [215, 95, 0], function: [0, 95, 135], string: [0, 135, 0], number: [215, 95, 0], comment: [106, 106, 106], operator: [0, 135, 175], constant: [215, 95, 0], variable: [215, 0, 0], punctuation: [94, 94, 94] }, name: "PaperColor Light", dark: false }, "rose-pine-dawn": { bg: [250, 244, 237], surface: [255, 250, 243], surface_alt: [242, 233, 222], sidebar: [241, 235, 229], fg: [87, 82, 121], muted: [103, 99, 125], subtle: [152, 147, 165], accent: [144, 122, 169], code_bg: [255, 250, 243], code_border: [152, 147, 165, 0.4], rule: [152, 147, 165, 0.4], accent_fg: [250, 244, 237], syntax: { keyword: [234, 157, 52], type: [215, 130, 126], function: [144, 122, 169], string: [40, 105, 131], number: [234, 157, 52], comment: [144, 140, 157], operator: [86, 148, 159], constant: [234, 157, 52], variable: [180, 99, 122], punctuation: [87, 82, 121] }, name: "Ros\xE9 Pine Dawn", dark: false }, "rose-pine-moon": { bg: [35, 33, 54], surface: [42, 39, 63], surface_alt: [57, 53, 82], sidebar: [30, 28, 46], fg: [224, 222, 244], muted: [150, 146, 174], subtle: [110, 106, 134], accent: [196, 167, 231], code_bg: [42, 39, 63], code_border: [110, 106, 134, 0.4], rule: [110, 106, 134, 0.4], accent_fg: [35, 33, 54], syntax: { keyword: [246, 193, 119], type: [234, 154, 151], function: [196, 167, 231], string: [62, 143, 176], number: [246, 193, 119], comment: [117, 113, 140], operator: [156, 207, 216], constant: [246, 193, 119], variable: [235, 111, 146], punctuation: [224, 222, 244] }, name: "Ros\xE9 Pine Moon", dark: true }, "rose-pine": { bg: [25, 23, 36], surface: [31, 29, 46], surface_alt: [38, 35, 58], sidebar: [21, 20, 31], fg: [224, 222, 244], muted: [144, 140, 170], subtle: [110, 106, 134], accent: [196, 167, 231], code_bg: [31, 29, 46], code_border: [110, 106, 134, 0.4], rule: [110, 106, 134, 0.4], accent_fg: [25, 23, 36], syntax: { keyword: [246, 193, 119], type: [235, 188, 186], function: [196, 167, 231], string: [49, 116, 143], number: [246, 193, 119], comment: [110, 106, 134], operator: [156, 207, 216], constant: [246, 193, 119], variable: [235, 111, 146], punctuation: [224, 222, 244] }, name: "Ros\xE9 Pine", dark: true }, spacemacs: { bg: [31, 32, 34], surface: [40, 40, 40], surface_alt: [68, 65, 85], sidebar: [27, 28, 29], fg: [163, 163, 163], muted: [184, 184, 184], subtle: [88, 88, 88], accent: [79, 151, 215], code_bg: [40, 40, 40], code_border: [88, 88, 88, 0.4], rule: [88, 88, 88, 0.4], accent_fg: [31, 32, 34], syntax: { keyword: [163, 29, 177], type: [177, 149, 29], function: [79, 151, 215], string: [103, 177, 29], number: [255, 165, 0], comment: [113, 113, 113], operator: [45, 149, 116], constant: [255, 165, 0], variable: [242, 36, 31], punctuation: [163, 163, 163] }, name: "Spacemacs", dark: true }, "summerfruit-light": { bg: [255, 255, 255], surface: [224, 224, 224], surface_alt: [208, 208, 208], sidebar: [246, 246, 246], fg: [16, 16, 16], muted: [0, 0, 0], subtle: [158, 158, 158], accent: [55, 119, 230], code_bg: [224, 224, 224], code_border: [176, 176, 176, 0.4], rule: [176, 176, 176, 0.4], accent_fg: [255, 255, 255], syntax: { keyword: [173, 0, 161], type: [171, 168, 0], function: [55, 119, 230], string: [0, 201, 24], number: [253, 137, 0], comment: [123, 123, 123], operator: [31, 170, 170], constant: [253, 137, 0], variable: [255, 0, 134], punctuation: [16, 16, 16] }, name: "Summerfruit Light", dark: false }, "synth-midnight-dark": { bg: [5, 6, 8], surface: [26, 27, 28], surface_alt: [40, 41, 42], sidebar: [4, 5, 7], fg: [193, 195, 196], muted: [163, 165, 166], subtle: [80, 81, 82], accent: [3, 174, 255], code_bg: [26, 27, 28], code_border: [71, 72, 73, 0.4], rule: [71, 72, 73, 0.4], accent_fg: [5, 6, 8], syntax: { keyword: [234, 92, 226], type: [201, 211, 100], function: [3, 174, 255], string: [6, 234, 97], number: [234, 119, 13], comment: [108, 109, 109], operator: [66, 255, 249], constant: [234, 119, 13], variable: [181, 59, 80], punctuation: [193, 195, 196] }, name: "Synth Midnight Terminal Dark", dark: true }, "tokyo-city-dark": { bg: [23, 29, 35], surface: [29, 37, 44], surface_alt: [40, 50, 58], sidebar: [20, 25, 30], fg: [216, 226, 236], muted: [183, 197, 211], subtle: [82, 98, 112], accent: [122, 162, 247], code_bg: [29, 37, 44], code_border: [82, 98, 112, 0.4], rule: [82, 98, 112, 0.4], accent_fg: [23, 29, 35], syntax: { keyword: [187, 154, 247], type: [183, 197, 211], function: [122, 162, 247], string: [158, 206, 106], number: [255, 158, 100], comment: [99, 114, 126], operator: [137, 221, 255], constant: [255, 158, 100], variable: [247, 118, 142], punctuation: [216, 226, 236] }, name: "Tokyo City Dark", dark: true }, "tokyo-night-storm": { bg: [36, 40, 59], surface: [22, 22, 30], surface_alt: [52, 58, 82], sidebar: [31, 34, 51], fg: [169, 177, 214], muted: [140, 144, 168], subtle: [87, 93, 121], accent: [42, 195, 222], code_bg: [22, 22, 30], code_border: [68, 75, 106, 0.4], rule: [68, 75, 106, 0.4], accent_fg: [36, 40, 59], syntax: { keyword: [187, 154, 247], type: [13, 185, 215], function: [42, 195, 222], string: [158, 206, 106], number: [169, 177, 214], comment: [96, 102, 128], operator: [180, 249, 248], constant: [169, 177, 214], variable: [192, 202, 245], punctuation: [169, 177, 214] }, name: "Tokyo Night Storm", dark: true }, twilight: { bg: [30, 30, 30], surface: [50, 53, 55], surface_alt: [70, 75, 80], sidebar: [26, 26, 26], fg: [167, 167, 167], muted: [162, 160, 163], subtle: [103, 98, 104], accent: [117, 135, 166], code_bg: [50, 53, 55], code_border: [95, 90, 96, 0.4], rule: [95, 90, 96, 0.4], accent_fg: [30, 30, 30], syntax: { keyword: [155, 133, 157], type: [249, 238, 152], function: [117, 135, 166], string: [143, 157, 106], number: [205, 168, 105], comment: [135, 131, 136], operator: [175, 196, 219], constant: [205, 168, 105], variable: [207, 106, 76], punctuation: [167, 167, 167] }, name: "Twilight", dark: true }, woodland: { bg: [35, 30, 24], surface: [48, 43, 37], surface_alt: [72, 65, 58], sidebar: [30, 26, 21], fg: [202, 188, 177], muted: [180, 164, 144], subtle: [157, 139, 112], accent: [136, 164, 211], code_bg: [48, 43, 37], code_border: [157, 139, 112, 0.4], rule: [157, 139, 112, 0.4], accent_fg: [35, 30, 24], syntax: { keyword: [187, 144, 226], type: [224, 172, 22], function: [136, 164, 211], string: [183, 186, 83], number: [202, 127, 50], comment: [157, 139, 112], operator: [110, 185, 88], constant: [202, 127, 50], variable: [211, 92, 92], punctuation: [202, 188, 177] }, name: "Woodland", dark: true }, zenburn: { bg: [56, 56, 56], surface: [64, 64, 64], surface_alt: [96, 96, 96], sidebar: [48, 48, 48], fg: [220, 220, 204], muted: [172, 172, 172], subtle: [111, 111, 111], accent: [124, 184, 187], code_bg: [64, 64, 64], code_border: [111, 111, 111, 0.4], rule: [111, 111, 111, 0.4], accent_fg: [56, 56, 56], syntax: { keyword: [220, 140, 195], type: [224, 207, 159], function: [124, 184, 187], string: [95, 127, 95], number: [223, 175, 143], comment: [140, 140, 140], operator: [147, 224, 227], constant: [223, 175, 143], variable: [220, 163, 163], punctuation: [220, 220, 204] }, name: "Zenburn", dark: true } };

// scenes/ui.ts
var PAL = { ...palettes_default, ...palettes16_default };
var lerp = (a, b, t) => a + (b - a) * t;
var clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
var css = (c, a = 1) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${(c[3] ?? 1) * a})`;
var mix = (a, b, t) => [0, 1, 2].map((i) => lerp(a[i], b[i], t));
var dark = (p) => p.bg[0] * 0.21 + p.bg[1] * 0.72 + p.bg[2] * 0.07 < 110;
var FONT = { ui: "InterV", med: "InterM", semi: "InterS", bold: "InterB", mono: "Mono", math: "LM", icon: "Icons" };
function T(c, s, x, y, { f = "ui", size = 16, col = [255, 255, 255], a = 1, al = "left", ls = 0 } = {}) {
  c.font = `${size}px ${FONT[f]}`;
  c.letterSpacing = ls + "px";
  c.textAlign = al;
  c.textBaseline = "alphabetic";
  c.fillStyle = css(col, a);
  if (f === "mono") {
    const g = [...s], n = g.length * size * 0.6, x0 = al === "center" ? x - n / 2 : x;
    c.textAlign = "left";
    g.forEach((ch, i) => c.fillText(ch, x0 + i * size * 0.6, y + size * 0.355));
    return n;
  }
  c.fillText(s, x, y + size * 0.355);
  const w = c.measureText(s).width;
  c.letterSpacing = "0px";
  return w;
}
var W = (c, s, f, size, ls = 0) => {
  c.font = `${size}px ${FONT[f]}`;
  c.letterSpacing = ls + "px";
  const w = c.measureText(s).width;
  c.letterSpacing = "0px";
  return w;
};
function rr(c, x, y, w, h, r, fill, stroke, lw = 1) {
  c.beginPath();
  c.roundRect(x, y, w, h, r);
  if (fill) {
    c.fillStyle = fill;
    c.fill();
  }
  if (stroke) {
    c.strokeStyle = stroke;
    c.lineWidth = lw;
    c.stroke();
  }
}
var SRC = `# Ingest pipeline

A reading arrives, is checked against its neighbours, and only then reaches the forecast.

\`\`\`mermaid
flowchart LR
  B[Buoy] --> G[Gateway]
  G --> C{In range?}
  C -->|yes| S[(Readings)]
  C -->|no| Q[Quarantine]
  S --> M[Tide model]
  M --> F[Forecast]
  Q --> R[Operator review]
\`\`\`

## Retry policy

Gateways retry with exponential backoff and jitter. After $n$ attempts, the expected wait is

$$
E[T_n] = \\sum_{k=0}^{n-1} \\frac{b \\cdot 2^k}{2} = \\frac{b\\,(2^n - 1)}{2}
$$

With a base of 200 ms, six attempts take about 6.3 seconds.

## Range check

\`\`\`rust
/// A reading is plausible when it stays close to its neighbours.
fn in_range(reading: &Reading, neighbours: &[Reading]) -> bool {
    let mean = neighbours.iter().map(|r| r.level).sum::<f64>()
        / neighbours.len() as f64;
    (reading.level - mean).abs() < MAX_DRIFT
}
\`\`\`

## Failure modes

- **Duplicate reading.** Writes are keyed by station and time, so a repeat changes nothing.
- **Clock drift.** The gateway stamps the arrival time next to the buoy time.
- **Lost gateway.** Buoys keep 72 hours of readings and send them when it returns.`.split("\n");
function tok(line, p, fence2) {
  const s = p.syntax;
  if (line.startsWith("```")) return [[line, s.punctuation]];
  if (fence2) return [[line, s.string]];
  const h = line.match(/^(#{1,6})( .*)$/);
  if (h) return [[h[1], s.punctuation], [h[2], p.accent]];
  const out2 = [];
  let rest = line;
  const b = line.match(/^- /);
  if (b) {
    out2.push(["- ", s.keyword]);
    rest = line.slice(2);
  }
  const re = /(\*\*.+?\*\*)|(_[^_]+_)/g;
  let i = 0, m;
  while (m = re.exec(rest)) {
    if (m.index > i) out2.push([rest.slice(i, m.index), p.fg]);
    out2.push([m[0], m[1] ? s.keyword : s.type]);
    i = re.lastIndex;
  }
  if (i < rest.length) out2.push([rest.slice(i), p.fg]);
  return out2;
}
var fence = false;
var FENCED = SRC.map((l) => {
  const f = l.startsWith("```");
  const r = fence && !f;
  if (f) fence = !fence;
  return r;
});
var ND = {
  B: { t: "Buoy", k: "r", x: 65.2, y: 82.9, w: 101.5, h: 33 },
  G: { t: "Gateway", k: "r", x: 199.7, y: 82.9, w: 101.5, h: 33 },
  C: { t: "In range?", k: "d", x: 341.5, y: 82.9, w: 116, h: 117 },
  S: { t: "Readings", k: "c", x: 497.5, y: 44.2, w: 96, h: 59.5, ty: 6 },
  Q: { t: "Quarantine", k: "r", x: 497.7, y: 122.4, w: 101.5, h: 33 },
  M: { t: "Tide model", k: "r", x: 631.5, y: 44.2, w: 102, h: 33 },
  F: { t: "Forecast", k: "r", x: 766.2, y: 44.2, w: 101.5, h: 33 },
  R: { t: "Operator review", k: "r", x: 631.5, y: 122.4, w: 102, h: 33 }
};
var ED = [["B", "G"], ["G", "C"], ["C", "S", "yes"], ["C", "Q", "no"], ["S", "M"], ["M", "F"], ["Q", "R"]];
var DW = 832;
var DH = 156.5;
function shape(c, p, n, x, y, w, h, arms, edge2, ea, fa) {
  const path = (full) => {
    c.beginPath();
    const l = x - w / 2, r = x + w / 2, t = y - h / 2, b = y + h / 2, q = full ? 1 : arms;
    if (n.k === "r") {
      const m = Math.max(5, w / 2 * q);
      c.moveTo(l + m, t);
      c.lineTo(l, t);
      c.lineTo(l, b);
      c.lineTo(l + m, b);
      if (full) {
        c.lineTo(r, b);
        c.lineTo(r, t);
        c.closePath();
      } else {
        c.moveTo(r - m, t);
        c.lineTo(r, t);
        c.lineTo(r, b);
        c.lineTo(r - m, b);
      }
    } else if (n.k === "d") {
      const Q = Math.max(q, 0.16), mx = w / 2 * Math.max(q, 5 / (w / 2)), my = h / 2 * Math.max(q, 1 - Math.min(1, q * 6), mx / (w / 2));
      c.moveTo(l + mx, y - my);
      c.lineTo(l, y);
      c.lineTo(l + mx, y + my);
      if (full) {
        c.lineTo(r, y);
        c.closePath();
      } else {
        c.moveTo(r - mx, y - my);
        c.lineTo(r, y);
        c.lineTo(r - mx, y + my);
      }
    } else {
      const e = full ? 8 * h / 59.5 : (8 / 59.5 + (0.5 - 8 / 59.5) * Math.max(0, 1 - arms * 2.5)) * h;
      if (full) {
        c.moveTo(l, t + e);
        c.bezierCurveTo(l, t - e / 3, r, t - e / 3, r, t + e);
        c.lineTo(r, b - e);
        c.bezierCurveTo(r, b + e / 3, l, b + e / 3, l, b - e);
        c.closePath();
      } else {
        const m = Math.max(4, w / 2 * q);
        c.moveTo(l + m, t);
        c.quadraticCurveTo(l, t, l, t + e);
        c.lineTo(l, b - e);
        c.quadraticCurveTo(l, b, l + m, b);
        c.moveTo(r - m, t);
        c.quadraticCurveTo(r, t, r, t + e);
        c.lineTo(r, b - e);
        c.quadraticCurveTo(r, b, r - m, b);
      }
    }
  };
  if (fa > 0) {
    path(true);
    c.fillStyle = css(p.surface, fa);
    c.fill();
  }
  if (ea > 0) {
    path(arms >= 1);
    c.strokeStyle = css(edge2, ea);
    c.lineWidth = 1.1;
    c.lineCap = "round";
    c.stroke();
    c.lineCap = "butt";
  }
  if (n.k === "c" && arms >= 1) {
    const e = 8 * h / 59.5;
    c.beginPath();
    c.moveTo(x - w / 2, y - h / 2 + e);
    c.bezierCurveTo(x - w / 2, y - h / 2 + e * 2.3, x + w / 2, y - h / 2 + e * 2.3, x + w / 2, y - h / 2 + e);
    c.strokeStyle = css(edge2, ea);
    c.lineWidth = 1.1;
    c.stroke();
  }
}
function edge(c, p, a, b, lab, q, col = p.muted, al = 1) {
  if (q <= 0) return;
  const ex = b.x - b.w / 2 - 3;
  c.strokeStyle = css(col, al * 0.8);
  c.fillStyle = css(col, al);
  c.lineWidth = 0.8;
  let tip = [ex, b.y];
  if (a.k === "d") {
    const up = b.y < a.y ? -1 : 1, sx = a.x + 39, sy = a.y + up * 19.5, mx = sx + 33, L = q;
    const P2 = (t) => {
      const u = 1 - t;
      return [u * u * sx + 2 * u * t * mx + t * t * (ex - 4), u * u * sy + 2 * u * t * b.y + t * t * b.y];
    };
    c.beginPath();
    c.moveTo(sx, sy);
    for (let i = 1; i <= 20; i++) c.lineTo(...P2(i / 20 * L));
    c.stroke();
    tip = P2(L);
    tip[0] += 4 * L;
  } else {
    const sx = a.x + a.w / 2;
    tip = [lerp(sx, ex, q), a.y + (b.y - a.y) * q];
    c.beginPath();
    c.moveTo(sx, a.y);
    c.lineTo(tip[0] - 5, tip[1]);
    c.stroke();
  }
  c.beginPath();
  c.moveTo(tip[0], tip[1]);
  c.lineTo(tip[0] - 6.5, tip[1] - 3.8);
  c.lineTo(tip[0] - 6.5, tip[1] + 3.8);
  c.fill();
  if (lab && q >= 0.7) {
    const lx = lab === "yes" ? 422.8 : 422.8, ly = b.y;
    c.fillStyle = css(p.code_bg, al);
    c.fillRect(lx - 9.5, ly - 7, 19, 14);
    T(c, lab, lx, ly, { f: "mono", size: 10.6, col: p.fg, al: "center", a: al });
  }
}
function diagram(c, p, x, y, w = DW) {
  const k = w / DW;
  c.save();
  c.translate(x, y);
  c.scale(k, k);
  rr(c, 0, 0, DW, DH, 8 / Math.max(k, 0.5), css(p.code_bg), css(p.code_border));
  const bord = mix(p.surface, dark(p) ? [255, 255, 255] : [0, 0, 0], 0.08);
  for (const [a, b, l] of ED) edge(c, p, ND[a], ND[b], l, 1);
  for (const n of Object.values(ND)) {
    shape(c, p, n, n.x, n.y, n.w, n.h, 1, bord, 1, 1);
    T(c, n.t, n.x, n.y + (n.ty || 0), { f: "mono", size: 10.6, col: p.fg, al: "center" });
  }
  c.restore();
  return DH * k;
}
function formula(c, p, cx, cy, s = 17.3, { a = 1, upto = 99, ga = null } = {}) {
  const w = (t, z) => W(c, t, "math", z), dr = (t, x, y, z) => {
    c.font = `${z}px LM`;
    c.textAlign = "left";
    c.fillStyle = css(p.fg, a);
    c.fillText(t, x, y);
    return w(t, z);
  };
  const z2 = s * 0.7, ax = s * 0.25;
  let measure = true, X = 0, base = cy + ax;
  const parts = [];
  const frac = (num3, den) => {
    const wd = Math.max(num3(0, 0, true), w(den, s));
    const x = X;
    if (!measure) {
      const nw = num3(0, 0, true);
      num3(x + (wd - nw) / 2, base - s * 0.68, false);
      dr(den, x + (wd - w(den, s)) / 2, base + s * 0.69, s);
      c.fillStyle = css(p.fg, a);
      c.fillRect(x, base - ax - 0.35, wd, 0.8);
    }
    X += wd;
  };
  const seq2 = (...r) => (x, y, m) => {
    let o = 0;
    for (const [t, sup] of r) {
      if (!m) dr(t, x + o, y - (sup ? s * 0.36 : 0), sup ? z2 : s);
      o += w(t, sup ? z2 : s);
    }
    return o;
  };
  const run = () => {
    const put = (t, z = s, dy = 0) => {
      if (!measure) dr(t, X, base + dy, z);
      X += w(t, z);
    };
    const g = [
      () => {
        put("\u{1D438}");
        put("[");
        put("\u{1D447}");
        put("\u{1D45B}", z2, s * 0.16);
        put("]");
        X += s * 0.28;
        put("=");
        X += s * 0.28;
      },
      () => {
        const S = s * 1.45, sw = w("\u2211", S), x = X;
        if (!measure) {
          dr("\u2211", x, base + s * 0.18, S);
          const l = "\u{1D458}=0", u = "\u{1D45B}\u22121";
          dr(l, x + (sw - w(l, z2)) / 2, base + s * 1.42, z2);
          dr(u, x + (sw - w(u, z2)) / 2, base - s * 1.28, z2);
        }
        X += sw + s * 0.1;
      },
      () => frac(seq2(["\u{1D44F}"], [" \u22C5 "], ["2"], ["\u{1D458}", 1]), "2"),
      () => {
        X += s * 0.28;
        put("=");
        X += s * 0.28;
      },
      () => frac(seq2(["\u{1D44F}"], [" (2"], ["\u{1D45B}", 1], [" \u2212 1)"]), "2")
    ];
    g.slice(0, measure ? 99 : upto).forEach((f, i) => {
      if (ga) a = ga[i];
      f();
      parts.push(X);
    });
  };
  run();
  const tot = X;
  measure = false;
  X = cx - tot / 2;
  parts.length = 0;
  run();
  return { w: tot, x0: cx - tot / 2, ends: parts };
}
var CODE = [
  [["/// A reading is plausible when it stays close to its neighbours.", "comment"]],
  [["fn", "keyword"], [" "], ["in_range", "function"], ["("], ["reading", "variable"], [": "], ["&", "operator"], ["Reading", "type"], [", "], ["neighbours", "variable"], [": "], ["&", "operator"], ["["], ["Reading", "type"], ["]) -> "], ["bool", "type"], [" {"]],
  [["    "], ["let", "keyword"], [" mean = neighbours.", "fg"], ["iter", "function"], ["()."], ["map", "function"], ["(|r| r.level).", "fg"], ["sum", "function"], ["::", "operator"], ["<"], ["f64", "type"], [">()"]],
  [["        / neighbours.", "fg"], ["len", "function"], ["() "], ["as", "keyword"], [" "], ["f64", "type"], [";"]],
  [["    (reading.level - mean).", "fg"], ["abs", "function"], ["() < "], ["MAX_DRIFT", "fg"]],
  [["}"]]
];
function codeLine(c, p, i, x, y, size = 13.6, { to = 999, a = 1 } = {}) {
  let col = 0;
  for (const [s, k] of CODE[i]) {
    if (col >= to) break;
    const t = s.slice(0, to - col);
    T(c, t, x + col * size * 0.6, y, { f: "mono", size, col: k === "fg" ? p.fg : k ? p.syntax[k] : p.syntax.punctuation, a });
    col += s.length;
  }
  return col;
}
function para(c, p, spans, x, y, w, size, lh, o = {}) {
  let cx = x, cy = y;
  for (const [s, f = "ui"] of spans) for (const wd of s.split(/(?<= )/)) {
    const ww = f === "math" ? W(c, wd, "math", size * 1.08) : W(c, wd.trimEnd(), f, size);
    if (cx + ww > x + w && cx > x) {
      cx = x;
      cy += lh;
    }
    T(c, wd, cx, cy, { f, size: f === "math" ? size * 1.08 : size, col: p.fg, ...o });
    cx += f === "math" ? ww : W(c, wd, f, size);
  }
  return cy;
}
var RETRY = [["Gateways retry with exponential backoff and jitter. After "], ["\u{1D45B}", "math"], [" attempts, the expected wait is"]];
var Y = { h1: 76, p1: 115, dia: 139.5, h2a: 350, p2: 387, math: 444, p3: 503, h2b: 565, code: 593, h2c: 789, li: 825 };
function codeBox(c, p, x, y) {
  rr(c, x, y, DW, 141, 8, css(p.code_bg), css(p.code_border));
}
var NW = 260;
var NH = 36;
var XG = 60;
var YG = 12;
var MAP = (() => {
  const row2 = (r) => r * (NH + YG), n = {};
  const add = (id2, t, lv, r, o = {}) => n[id2] = { t, x: lv * (NW + XG), y: row2(r), ...o };
  add("root", "tidepool", 0, 3.5, { root: 1, open: 1 });
  add("data", "data \xB7 1 file", 1, 0, { fold: 1, up: "root" });
  add("design", "design", 1, 2.5, { open: 1, up: "root" });
  ["api.md", "ingest.md", "storage.md", "tide-model.md"].forEach((t, i) => add(t, t, 2, 1 + i, { up: "design" }));
  add("notes", "notes \xB7 3 files", 1, 5, { fold: 1, up: "root" });
  add("reading", "reading \xB7 1 file", 1, 6, { fold: 1, up: "root" });
  add("readme", "README.md", 1, 7, { up: "root" });
  return n;
})();
var MAPW = 3 * NW + 2 * XG;
var MAPH = 7 * (NH + YG) + NH;

// scenes/window.ts
var WW = 1280;
var WH = 800;
var SIDE = 285;
var HEAD = 32.5;
var COL = 367;
var CW = 832;
var IC = { right: "\uE06F", down: "\uE06D", left: "\uE06E", folder: "\uE0D7", open: "\uE247", file: "\uE0CC", x: "\uE1B2", search: "\uE151", check: "\uE06C", gear: "\uE154", panel: "\uE21C", side: "\uE432", up: "\uE33D", save: "\uE14D", book: "\uE05F", pen: "\uE4F0", fork: "\uE28D", keys: "\uE284", plus: "\uE13D", minus: "\uE11C", scan: "\uE257" };
function icon(c, g, x, y, size, col, a = 1) {
  c.font = `${size}px Icons`;
  c.textAlign = "center";
  c.textBaseline = "middle";
  c.fillStyle = css(col, a);
  c.fillText(g, x, y);
  c.textBaseline = "alphabetic";
}
var isDark = (p) => p.bg[0] * 0.21 + p.bg[1] * 0.72 + p.bg[2] * 0.07 < 110;
var tint = (p, a) => isDark(p) ? [255, 255, 255, a] : [0, 0, 0, a];
var picked = (p) => p.tree_selected_bg ?? [...p.accent.slice(0, 3), 0.16];
function chrome(c, p, s, content) {
  const side = s.side ?? 1, left = SIDE * side;
  c.fillStyle = css(p.sidebar);
  c.fillRect(0, 0, WW, WH);
  c.save();
  c.beginPath();
  c.roundRect(left, 0, WW - left + 20, WH + 20, 16 * side);
  c.fillStyle = css(p.bg);
  c.fill();
  c.clip();
  c.save();
  c.beginPath();
  c.rect(left, HEAD, WW - left, WH - HEAD);
  c.clip();
  content();
  c.restore();
  c.fillStyle = css(p.bg);
  c.fillRect(left, 0, WW - left, HEAD);
  c.fillStyle = css(p.rule);
  c.fillRect(left, HEAD - 0.5, WW - left, 1);
  const bx = lerp(25, 310, side);
  icon(c, IC.left, bx, 15.5, 15, p.muted);
  icon(c, IC.right, bx + 31.5, 15.5, 15, p.subtle);
  const mid = 640, cr = s.crumbs ?? 0;
  if (cr < 0.5) T(c, s.title, mid, 15.5, { size: 12.6, col: p.muted, al: "center", a: 1 - 2 * cr });
  if (cr > 0.5) {
    const a = 2 * cr - 1;
    T(c, "tidepool", 575, 15.5, { size: 12.6, col: p.fg, a });
    icon(c, IC.right, 634, 15.5, 12, p.muted, a);
    T(c, s.title, 646, 15.5, { size: 12.6, col: p.muted, a });
  }
  rr(c, 1028, 3, 106, 26, 8, css(tint(p, 0.045)));
  rr(c, 1030 + 35 * (s.view ?? 0), 5, 32, 22, 6, css(tint(p, 0.13)));
  [IC.book, IC.pen, IC.fork].forEach((g, i) => icon(c, g, 1046 + 35 * i, 15.8, 14, mix(p.muted, p.fg, clamp(1 - Math.abs((s.view ?? 0) - i)))));
  [[IC.save, 1159], [IC.search, 1191], ["\uE181", 1223], [IC.gear, 1255]].forEach(([g, x]) => icon(c, g, x, 15.8, 14, g === IC.save ? p.subtle : p.muted));
  c.restore();
  if (side <= 0) return;
  c.save();
  c.translate(left - SIDE, 0);
  c.beginPath();
  c.rect(0, 0, SIDE, WH);
  c.clip();
  T(c, "tidepool", 16, 16, { f: "semi", size: 12.8, col: p.fg });
  rr(c, 134, 1.5, 106, 30, 8, css(tint(p, 0.045)));
  rr(c, 136, 3, 43, 27, 6, css(tint(p, 0.14)));
  T(c, "Files", 157.5, 16, { f: "med", size: 12.4, col: p.fg, al: "center" });
  T(c, "Outline", 209, 16, { size: 12.4, col: p.muted, al: "center" });
  icon(c, IC.panel, 257, 16, 14, p.muted);
  let y = 56.3;
  for (const tab of s.tabs) {
    if (tab.q <= 0) continue;
    const yy = y - 12 * (1 - tab.q);
    if (tab.on > 0) rr(c, 8, yy - 14, 264, 28, 6, css(picked(p), tab.on * tab.q));
    icon(c, IC.file, 22, yy, 12.5, p.muted, tab.q);
    T(c, tab.t, 36, yy, { size: 13, col: mix(p.muted, p.fg, tab.on), a: tab.q });
    icon(c, IC.x, 260, yy - 0.5, 11, p.muted, tab.q);
    y += 29 * tab.q;
  }
  c.fillStyle = css(p.rule);
  c.fillRect(16, y - 6.3, 248, 1);
  y += 16.7;
  const rows = tree(s.design ?? 0), top = y;
  if (s.sel && s.sel[1] > 0) rr(c, 8, top + s.sel[0] - 13, 264, 26, 6, css(picked(p), s.sel[1]));
  for (const r of rows) {
    const yy = top + r.y;
    if (r.a <= 0) continue;
    const x = 54 + 14 * r.lv;
    if (r.dir) {
      c.save();
      c.translate(22, yy);
      c.rotate(r.turn * Math.PI / 2);
      icon(c, IC.right, 0, 0, 11.5, p.muted, r.a);
      c.restore();
      icon(c, r.turn > 0.5 ? IC.open : IC.folder, 40, yy, 13, p.muted, r.a);
    } else icon(c, IC.file, x - 14, yy, 12.5, p.muted, r.a);
    T(c, r.t, x, yy, { f: r.dir ? "med" : "ui", size: 13, col: p.fg, a: r.a });
  }
  c.restore();
}
var KIDS = ["api.md", "ingest.md", "storage.md", "tide-model.md"];
function tree(d) {
  const R = 26, out2 = [{ t: "data", dir: 1, turn: 0, y: 0, a: 1, lv: 0 }, { t: "design", dir: 1, turn: d, y: R, a: 1, lv: 0 }];
  KIDS.forEach((t, i) => out2.push({ t, y: R + (i + 1) * R * d, a: clamp(d * 2.4 - 0.8 - i * 0.15), lv: 1 }));
  ["notes", "reading"].forEach((t, i) => out2.push({ t, dir: 1, turn: 0, y: R * 2 + i * R + 4 * R * d, a: 1, lv: 0 }));
  out2.push({ t: "README.md", y: R * 4 + 4 * R * d, a: 1, lv: 0 });
  return out2;
}
var treeY = (name2, d) => {
  const r = tree(d).find((v) => v.t === name2);
  return r.y;
};
function footer(c, p, words, a = 1) {
  if (a <= 0) return;
  const s = `${words} words \xB7 1 min read`, w = W(c, s, "ui", 11.8) + 23;
  rr(c, 1265 - w, 766.5, w, 23, 11.5, css(p.bg, a), css(p.rule, a));
  T(c, s, 1265 - w + 11.5, 778, { size: 11.8, col: p.muted, a });
  icon(c, IC.keys, 1253, 741.5, 14, p.muted, a);
}
function table(c, p, x, y, cols, head, rows, { rh = 43.7, hh = 43, w = CW, link = -1 } = {}) {
  const h = hh + rows.length * rh;
  c.save();
  c.beginPath();
  c.roundRect(x, y, w, h, 10);
  c.clip();
  c.fillStyle = css(p.surface);
  c.fillRect(x, y, w, h);
  c.fillStyle = css(p.surface_alt);
  c.fillRect(x, y, w, hh);
  head.forEach((t, i) => T(c, t, x + cols[i], y + hh / 2, { f: "semi", size: 16, col: p.fg }));
  rows.forEach((r, j) => {
    const yy = y + hh + rh * j;
    c.fillStyle = css(p.rule);
    c.fillRect(x, yy, w, 1);
    r.forEach((t, i) => {
      const l = i === link, tw = T(c, t, x + cols[i], yy + rh / 2, { size: 16, col: l ? p.accent : p.fg });
      if (l) {
        c.fillStyle = css(p.accent);
        c.fillRect(x + cols[i], yy + rh / 2 + 8, tw, 1);
      }
    });
  });
  c.restore();
  rr(c, x + 0.5, y + 0.5, w - 1, h - 1, 10, null, css(p.code_border));
}
var PRIN = [["Late data is normal.", "A buoy can be offline for a day and still count."], ["Every number has a source.", "Forecasts link to the readings behind them."], ["Small enough to run at a harbour office.", "One binary, one disk."]];
var WEEK = [["Retry readings that arrive out of order", 1], ["Publish the error budget for each station", 1], ["Compare the model with the 2025 storm season", 0]];
function readme(c, p, { week = 1, hit = 0 } = {}) {
  T(c, "Tidepool", COL, 76, { f: "semi", size: 30, col: p.fg });
  T(c, "Tidepool collects water-level readings from small coastal sensors and turns them into tide forecasts that", COL, 115.3, { size: 16, col: p.fg });
  T(c, "anyone can read.", COL, 139.3, { size: 16, col: p.fg });
  c.fillStyle = css(p.accent);
  c.beginPath();
  c.roundRect(COL, 163, 3, 28, 1.5);
  c.fill();
  T(c, "This folder is plain Markdown. There is no import step and no database.", 384, 177.3, { size: 16, col: p.fg });
  T(c, "Where to start", COL, 245, { f: "semi", size: 24, col: p.fg });
  table(c, p, COL, 273, [15, 246.5, 631], ["Page", "What it covers", "Status"], [["Ingest pipeline", "How a reading becomes a forecast", "Reviewed"], ["Tide model", "The harmonic model and its error", "Draft"], ["Storage layout", "Tables, retention, backups", "Reviewed"], ["Release plan", "What ships, and when", "In progress"]], { link: 0 });
  T(c, "Principles", COL, 545, { f: "semi", size: 24, col: p.fg });
  PRIN.forEach(([b, s], i) => {
    const y = 580.4 + i * 29;
    c.fillStyle = css(p.muted);
    c.beginPath();
    c.arc(371, y + 1, 2.6, 0, 7);
    c.fill();
    const w = T(c, b, 392, y, { f: "bold", size: 16, col: p.fg });
    T(c, s, 392 + w + 5, y, { size: 16, col: p.fg });
  });
  T(c, "This week", COL, 701, { f: "semi", size: 24, col: p.fg });
  WEEK.forEach(([s, on], i) => {
    const y = 736 + i * 29;
    box(c, p, COL, y - 7, on);
    if (i || week > 0) {
      if (!i && hit > 0) rr(c, 390, y - 11, 42, 22, 3, css(p.match_current_bg ?? p.accent, hit));
      T(c, s, 392, y, { size: 16, col: p.fg, a: i ? 1 : week });
    }
  });
}
function box(c, p, x, y, on) {
  rr(c, x + 0.5, y, 13.5, 13.5, 3.5, on ? css(p.accent) : null, css(on ? p.accent : p.muted), 1.2);
  if (on) {
    c.strokeStyle = css(p.accent_fg);
    c.lineWidth = 1.5;
    c.lineCap = c.lineJoin = "round";
    c.beginPath();
    c.moveTo(x + 4, y + 7);
    c.lineTo(x + 6.4, y + 9.4);
    c.lineTo(x + 10.6, y + 4.6);
    c.stroke();
    c.lineCap = "butt";
    c.lineJoin = "miter";
  }
}
function row(c, p, cx, y, s, parts) {
  const z = (k) => k === "sup" || k === "sub" ? s * 0.7 : k === "sum" ? s * 1.45 : s, wd = ([t, k]) => typeof t === "number" ? t * s : W(c, t, "math", z(k));
  let x = cx - parts.reduce((a, q) => a + wd(q), 0) / 2;
  const base = y + s * 0.25;
  const put = (t, X, Yy, zz) => {
    c.font = `${zz}px LM`;
    c.textAlign = "left";
    c.fillStyle = css(p.fg);
    c.fillText(t, X, Yy);
  };
  for (const q of parts) {
    const [t, k, lo, hi] = q, w = wd(q);
    if (typeof t !== "number") {
      put(t, x, base + (k === "sup" ? -s * 0.38 : k === "sub" ? s * 0.16 : k === "sum" ? s * 0.18 : 0), z(k));
      if (lo) {
        put(lo, x + (w - W(c, lo, "math", s * 0.7)) / 2, base + s * 1.42, s * 0.7);
        put(hi, x + (w - W(c, hi, "math", s * 0.7)) / 2, base - s * 1.28, s * 0.7);
      }
      if (k === "hat") put("\u02C6", x + w * 0.22, base - s * 0.12, s);
    }
    x += w;
  }
}
var TIDE1 = [["\u210E(\u{1D461})"], [0.28], ["="], [0.28], ["\u{1D44D}"], ["0", "sub"], [0.22], ["+"], [0.22], ["\u2211", "sum", "\u{1D456}=1", "\u{1D441}"], [0.17], ["\u{1D434}"], ["\u{1D456}", "sub"], [0.17], ["cos"], [0.1], ["(\u{1D714}"], ["\u{1D456}", "sub"], ["\u{1D461}"], [0.22], ["+"], [0.22], ["\u{1D711}"], ["\u{1D456}", "sub"], [")"]];
var TIDE2 = [["\u{1D6FD}", "hat"], [0.28], ["="], [0.28], ["(\u{1D44B}"], ["\u22A4", "sup"], ["\u{1D44B})"], ["\u22121", "sup"], [0.1], ["\u{1D44B}"], ["\u22A4", "sup"], ["\u{1D466}"]];
function tide(c, p) {
  T(c, "Tide model", COL, 76, { f: "semi", size: 30, col: p.fg });
  T(c, "The water level is a sum of cosines, one for each pull of the moon and the sun.", COL, 115.3, { size: 16, col: p.fg });
  row(c, p, COL + CW / 2, 166, 17.3, TIDE1);
  T(c, "Fitting is a least-squares problem over a year of readings:", COL, 219, { size: 16, col: p.fg });
  row(c, p, COL + CW / 2, 262, 17.3, TIDE2);
  T(c, "Constituents", COL, 330, { f: "semi", size: 24, col: p.fg });
  table(c, p, COL, 358, [15, 246.5, 440], ["Name", "Period (h)", "Cause"], [["M2", "12.42", "Moon, twice a day"], ["S2", "12.00", "Sun, twice a day"], ["N2", "12.66", "The moon\u2019s elliptical orbit"], ["K1", "23.93", "Moon and sun, once a day"]]);
  T(c, "Error budget", COL, 630, { f: "semi", size: 24, col: p.fg });
  T(c, "The forecast stays within 8 cm at 95% of stations. Storm surge is not part of this model.", COL, 666, { size: 16, col: p.fg });
  T(c, "Fitting", COL, 730, { f: "semi", size: 24, col: p.fg });
}
function preview(c, p, which, x, y) {
  const t = (s, yy, o = {}) => T(c, s, x, y + yy, { size: 16, col: p.fg, ...o }), P2 = (s, yy) => para(c, p, typeof s === "string" ? [[s]] : s, x, y + yy, 344, 16, 24), H1 = { f: "semi", size: 30 }, H2 = { f: "semi", size: 24 };
  if (which === "ingest.md") {
    t("Ingest pipeline", 26, H1);
    P2(SRC[2], 64);
    diagram(c, p, x, y + 137, 344);
    t("Retry policy", 264, H2);
    P2(RETRY, 301);
    formula(c, p, x + 172, y + 385);
    P2(SRC[23], 442);
    t("Range check", 528, H2);
    rr(c, x, y + 556, 344, 141, 8, css(p.code_bg), css(p.code_border));
    c.save();
    c.beginPath();
    c.rect(x, y + 556, 340, 141);
    c.clip();
    CODE.forEach((_, i) => codeLine(c, p, i, x + 15, y + 578 + i * 19.6));
    c.restore();
  }
  if (which === "storage.md") {
    t("Storage layout", 26, H1);
    P2("Readings are append-only. Forecasts can always be rebuilt from them.", 64);
    rr(c, x, y + 113, 344, 132, 8, css(p.code_bg), css(p.code_border));
    const N = { a: ["station", 52, 70], b: ["reading", 158, 40], c: ["daily_summary", 278, 32], d: ["forecast", 278, 98] };
    c.strokeStyle = css(p.muted, 0.8);
    c.lineWidth = 1;
    for (const [u, v] of ["ab", "bc", "bd", "ad"]) {
      const [, x0, y0] = N[u], [, x1, y1] = N[v], w1 = v === "c" ? 52 : 38;
      c.beginPath();
      c.moveTo(x + x0 + 34, y + 113 + y0);
      c.lineTo(x + x1 - w1, y + 113 + y1);
      c.stroke();
    }
    for (const k in N) {
      const [s, nx, ny] = N[k];
      c.beginPath();
      c.ellipse(x + nx, y + 113 + ny, k === "c" ? 52 : 38, 15, 0, 0, 7);
      c.fillStyle = css(p.surface);
      c.fill();
      c.stroke();
      T(c, s, x + nx, y + 113 + ny, { f: "mono", size: 10.5, col: p.fg, al: "center" });
    }
    t("Retention", 300, H2);
    P2("Raw readings are kept for two years. Daily summaries are kept forever.", 337);
    t("Backups", 420, H2);
    P2("One snapshot every night, copied to a second machine. A restore is tested every month.", 457);
  }
  if (which === "tide-model.md") {
    t("Tide model", 26, H1);
    P2("The water level is a sum of cosines, one for each pull of the moon and the sun.", 64);
    row(c, p, x + 172, y + 141, 17.3, TIDE1);
    P2("Fitting is a least-squares problem over a year of readings:", 198);
    row(c, p, x + 172, y + 263, 17.3, TIDE2);
    t("Constituents", 325, H2);
    table(c, p, x, y + 352, [15, 85, 185], ["Name", "Period", "Cause"], [["M2", "12.42", "Moon"], ["S2", "12.00", "Sun"], ["N2", "12.66", "Moon"], ["K1", "23.93", "Both"]], { w: 344 });
  }
}
var RES = [
  ["ingest.md", "design", 99.5, 2, "Ingest pipeline", [[14, "```"], [16, "## Retry policy"], [18, "Gateways retry with exponential backoff and jitter. After $n$ attempts, the expected wait is"]]],
  ["standup.md", "notes", 213.6, 0, "Stand-up", [[1, "# Stand-up"], [3, "- Gateway retry is live at both harbours."], [4, "- The storm season comparison starts on Monday."], [5, "- Quarantine had 14 readings, all from one buoy with a loose cable."]]],
  ["operator-guide.md", "notes", 346, 0, "Operator guide \u203A When a gateway goes quiet", [[7, "## When a gateway goes quiet"], [9, "Buoys hold 72 hours of data. A retry fills the gap when the gateway returns."]]],
  ["api.md", "design", 441, 0, "Forecast API \u203A Limits", [[11, "## Limits"], [13, "Sixty requests a minute for each key. A gateway retry does not count."]]],
  ["README.md", "", 536.5, 0, "Tidepool \u203A This week", [[22, "## This week"], [24, "- [x] Retry readings that arrive out of order"], [25, "- [x] Publish the error budget for each station"], [26, "- [ ] Compare the model with the 2025 storm season"]]]
];
var RESBOX = RES.map((r) => [r[2] + 15, 29 + r[5].length * 18.5]);
function search(c, p, { typed, caret, come, sel, selA, count, gone = 0 }) {
  T(c, "retry".slice(0, typed), 311, 55, { size: 16, col: p.fg });
  const cx = 311 + W(c, "retry".slice(0, typed), "ui", 16);
  if (caret) {
    c.fillStyle = css(p.fg);
    c.fillRect(cx + 1, 46, 1.2, 18);
  }
  if (typed < 1) T(c, "Search in tidepool", 315, 55, { size: 16, col: p.subtle });
  T(c, "6 matches in 5 files", 1072, 55, { size: 12.6, col: p.subtle, a: count });
  icon(c, IC.x, 1045, 55, 13, p.muted, clamp(typed));
  icon(c, IC.search, 1209, 55, 14, p.muted);
  icon(c, IC.x, 1251, 55, 14, p.muted);
  c.fillStyle = css(p.rule);
  c.fillRect(SIDE, 78, WW - SIDE, 1);
  const i0 = Math.floor(sel), f = sel - i0, A = RESBOX[i0], B = RESBOX[Math.min(4, i0 + 1)];
  if (selA > 0) rr(c, 295, lerp(A[0], B[0], f), 975, lerp(A[1], B[1], f), 6, css(tint(p, 0.1), selA));
  RES.forEach(([name2, dir, y, n, crumb, lines], i) => {
    const q = come(i);
    if (q <= 0) return;
    c.save();
    c.globalAlpha *= clamp(q * 1.5);
    c.translate(0, (1 - q) * 22);
    icon(c, IC.down, 309, y, 12, p.accent);
    let x = 324 + T(c, name2, 324, y, { size: 13.4, col: p.accent });
    if (n) x += 8 + T(c, String(n), x + 8, y, { size: 12.6, col: p.muted });
    T(c, dir, x + 8, y, { size: 12.6, col: p.subtle });
    T(c, crumb, 352, y + 28.6, { size: 11.9, col: p.muted });
    const on = clamp(1 - Math.abs(sel - i) * 2) * selA;
    lines.forEach(([no, s], j) => {
      const yy = y + 48.5 + j * 18.5, m = s.search(/retry/i), S = 12.95, a = gone && i === 4 && j === 1 ? 1 - gone : 1;
      if (a <= 0) return;
      T(c, String(no), 340 - String(no).length * S * 0.6, yy, { f: "mono", size: S, col: p.subtle, a });
      if (m >= 0) {
        c.fillStyle = css(mix(p.match_bg, p.match_current_bg, on), lerp(p.match_bg[3], p.match_current_bg[3], on) * a);
        c.fillRect(352 + m * S * 0.6, yy - 9, Math.max(1, typed) * S * 0.6, 18);
      }
      T(c, s, 352, yy, { f: "mono", size: S, col: m >= 0 && (i || j === 1) ? p.fg : p.muted, a });
      if (m >= 0) T(c, s.slice(m, m + 5), 352 + m * S * 0.6, yy, { f: "mono", size: S, col: p.fg, a });
    });
    c.restore();
  });
  T(c, "\u2191\u2193 move \xB7 Enter open \xB7 Tab more from the file \xB7 esc exit", 299, 786.5, { size: 11.6, col: p.subtle });
}

// scenes/main.ts
var STEPS = { open: 0, read: 2.5, map: 7.4, search: 12.3, theme: 17.3 };
var meta = { width: 1920, height: 1200, duration: 23.4, fps: 60, background: "#282c34", loop: true };
var params = {};
var makeCanvas = (w, h) => new OffscreenCanvas(w, h);
async function setup(ctx) {
  makeCanvas = ctx.makeCanvas ?? makeCanvas;
  tiles.clear();
}
var P = PAL.ONE_DARK;
var OR = P.accent;
var io = (t) => t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2;
var out = (t) => 1 - (1 - t) ** 4;
var sine = (t) => (1 - Math.cos(Math.PI * t)) / 2;
var lin = (t) => t;
var quint = (t) => t < 0.5 ? 16 * t ** 5 : 1 - (2 - 2 * t) ** 5 / 2;
var at = (t, a, b, e = out) => e(clamp((t - a) / (b - a)));
var GX = 64;
var PX = WW + GX;
var PY = WH + GX;
var COLS = 7;
var GRID = [
  // 41 themes; the film arrives here in Dracula and leaves in One Dark. Light ones never touch.
  ["GITHUB_DARK", "catppuccin-latte", "zenburn", "atelier-forest", "SOLARIZED_LIGHT", "TOKYO_NIGHT", "horizon-dark"],
  ["ONE_LIGHT", "everforest-dark-hard", "rose-pine", "gruvbox-material-light-medium", "catppuccin-mocha", "oceanicnext", "papercolor-light"],
  ["monokai", "ayu-dark", "SOLARIZED_DARK", "DRACULA", "GRUVBOX_DARK", "summerfruit-light", "atelier-sulphurpool"],
  ["material-palenight", "MAC_LIGHT", "twilight", "catppuccin-frappe", "ONE_DARK", "NORD", "woodland"],
  ["spacemacs", "papercolor-dark", "GITHUB_LIGHT", "ayu-mirage", "rose-pine-moon", "material-darker", "rose-pine-dawn"],
  ["tokyo-city-dark", "gruvbox-material-dark-medium", "catppuccin-macchiato", "MAC_DARK", "synth-midnight-dark", "tokyo-night-storm"]
];
var TILES = GRID.flatMap((r, j) => r.map((k, i) => ({ k, i, j, x: (i - 3 + (r.length < COLS ? 0.5 : 0)) * PX, y: (j - 2) * PY })));
var HOME = TILES.find((v) => v.k === "ONE_DARK");
var WZ = 1280 / (7 * PX + 190);
var WCY = 2.5 * PY - 2 * PY + WH / 2 - GX / 2 + GX / 2;
var CAM = [
  [0, 0, 640, 400, 1],
  [1.35, 0.8, 640, 330, 1.5],
  [3, 0.95, 783, 286, 1.4],
  [5.35, 1.15, 783, 512, 1.4],
  [7.2, 0.85, 640, 400, 1],
  [13.35, 0.9, 780, 312.5, 1.28],
  [15.75, 1.1, 780, 487.5, 1.28],
  [17.45, 0.95, 640, 400, 1],
  [20.95, 1.25, 640, WCY, WZ],
  [23.05, 1.25, HOME.x + 640, HOME.y + 400, 1]
];
function camera(t) {
  let [, , x, y, z] = CAM[0];
  for (const [b, d, X, Yy, Z] of CAM.slice(1)) {
    const e = at(t, b - d, b, Math.abs(Z / z - 1) > 2 || Z < 0.5 ? quint : io);
    if (e <= 0) continue;
    const zz = Math.exp(lerp(Math.log(z), Math.log(Z), e)), w = Math.abs(Z / z - 1) > 0.02 ? (1 / z - 1 / zz) / (1 / z - 1 / Z) : e;
    x = lerp(x, X, w);
    y = lerp(y, Yy, w);
    z = zz;
  }
  return { x, y, z };
}
var FILES = [["api.md", "design"], ["ingest.md", "design"], ["storage.md", "design"], ["tide-model.md", "design"], ["operator-guide.md", "notes"], ["release-plan.md", "notes"], ["standup.md", "notes"], ["README.md", ""]];
var T0 = 0.5;
var KEY = (i) => 1 + i * 0.095;
var ENTER = 1.98;
var OPEN = 2.06;
function palette(c, t) {
  const q = at(t, T0, T0 + 0.38), go = at(t, OPEN, OPEN + 0.5, io);
  if (q <= 0 || go >= 1) return;
  c.fillStyle = `rgba(0,0,0,${0.27 * at(t, T0, T0 + 0.25, lin) * (1 - at(t, OPEN, OPEN + 0.25, lin))})`;
  c.fillRect(0, 0, WW, WH);
  const n = Math.min(6, Math.max(0, Math.floor((t - KEY(0)) / 0.095) + 1)), word = "ingest".slice(0, t < KEY(0) ? 0 : n), a = clamp(q * 1.6) * (1 - at(t, OPEN, OPEN + 0.16, lin));
  if (a > 0) {
    c.save();
    c.globalAlpha *= a;
    c.translate(640, 400);
    const s = lerp(0.965, 1, q);
    c.scale(s, s);
    c.translate(-640, -400 - (1 - q) * 10);
    c.save();
    c.shadowColor = "rgba(0,0,0,.45)";
    c.shadowBlur = 40 * 1.5;
    c.shadowOffsetY = 14;
    rr(c, 340, 166, 600, 468, 14, "rgb(50,53,61)");
    c.restore();
    rr(c, 340.5, 166.5, 599, 467, 14, null, css(P.code_border));
    icon(c, IC.search, 363, 189, 14, P.muted);
    icon(c, IC.x, 917, 189, 14, P.muted);
    if (!word) T(c, "Go to file", 383, 189, { size: 16, col: P.subtle });
    const w = T(c, word, 380, 189, { size: 16, col: P.fg });
    if (t > KEY(5) + 0.2 ? t % 0.9 < 0.6 : 1) {
      c.fillStyle = css(P.fg);
      c.fillRect(380 + w + 1, 179.5, 1.3, 19);
    }
    c.fillStyle = css(P.rule);
    c.fillRect(340, 212, 600, 1);
    const cut = [KEY(0), KEY(1)], keep = (f) => /i.*n.*g/.test(f) ? 3 : /i/.test(f) ? 1 : 0;
    let y = 234, first = 1;
    for (const [f, d] of FILES) {
      const k = keep(f), gone = k === 3 && f === "ingest.md" ? 0 : at(t, cut[k ? 1 : 0], cut[k ? 1 : 0] + 0.24, io), h = 1 - gone;
      if (h > 0.01) {
        T(c, f, 382, y, { size: 14.2, col: P.fg, a: h * h });
        icon(c, IC.file, 366, y, 13, P.muted, h * h);
        T(c, d, 382 + W(c, f, "ui", 14.2) + 9, y, { size: 12.4, col: P.subtle, a: h * h });
      }
      if (first || f === "ingest.md") first = 0;
      y += 34 * h;
    }
    c.globalCompositeOperation = "destination-over";
    c.globalCompositeOperation = "source-over";
    const press = at(t, ENTER, ENTER + 0.07, lin);
    rr(c, 348, 218, 584, 32, 6, css([255, 255, 255, 0.1 + 0.1 * press]));
    c.restore();
  }
  if (go > 0) {
    const x = lerp(348, SIDE, go), y = lerp(218, HEAD, go), w = lerp(584, WW - SIDE, go), h = lerp(32, WH - HEAD, go);
    rr(c, x, y, w, h, 6 * (1 - go), css(mix([72, 75, 83], P.bg, at(go, 0.1, 0.8, lin))));
    T(c, "ingest.md", lerp(382, COL, go), lerp(234, Y.h1, go), { size: lerp(14.2, 20, go), col: P.fg, a: 1 - at(go, 0.25, 0.7, lin) });
    c.save();
    c.beginPath();
    c.rect(x, y, w, h);
    c.clip();
    c.globalAlpha *= at(go, 0.45, 1, lin);
    reading(c, t);
    c.restore();
  }
}
var BAR = [[2.62, 44], [3.02, 128], [3.42, 304], [4.28, 330], [4.72, 414], [5.12, 520], [5.5, 584], [6.12, 742], [6.4, 812]];
var barY = (t) => {
  let i = 0;
  while (i < BAR.length - 2 && t > BAR[i + 1][0]) i++;
  const [a, u] = BAR[i], [b, v] = BAR[i + 1];
  return lerp(u, v, clamp((t - a) / (b - a)));
};
var smoothBar = (t) => {
  let s = 0;
  for (let i = -4; i <= 4; i++) s += barY(t + i * 0.035);
  return s / 9;
};
var when = (y) => {
  let lo = 2.4, hi = 6.6;
  for (let i = 0; i < 16; i++) {
    const m = (lo + hi) / 2;
    smoothBar(m) < y ? lo = m : hi = m;
  }
  return lo;
};
var WHEN = {};
var met = (y) => WHEN[y] ??= when(y);
var raw = (c, i, y, size = 14, x = COL) => {
  let n = 0;
  for (const [s, k] of tok(SRC[i], P, FENCED[i])) {
    T(c, s, x + n * size * 0.6, y, { f: "mono", size, col: k });
    n += s.length;
  }
};
function reading(c, t) {
  const y = smoothBar(t), on = t > 2.4 && t < 6.6;
  if (t > 7) {
    c.save();
    reader(c, 99);
    c.restore();
    return;
  }
  c.save();
  c.beginPath();
  c.rect(SIDE, 0, WW, y);
  c.clip();
  reader(c, t);
  c.restore();
  if (y < WH) {
    c.save();
    c.beginPath();
    c.rect(SIDE, y, WW, WH);
    c.clip();
    raw(c, 0, Y.h1, 15);
    raw(c, 2, Y.p1, 15);
    for (let i = 4; i < 14; i++) raw(c, i, Y.dia + 8 + (i - 4) * 15.6, 12.6);
    raw(c, 15, Y.h2a, 15);
    raw(c, 17, Y.p2, 14.4);
    raw(c, 19, Y.math - 24, 14);
    raw(c, 20, Y.math, 14);
    raw(c, 21, Y.math + 24, 14);
    raw(c, 23, Y.p3, 15);
    raw(c, 25, Y.h2b, 15);
    for (let i = 27; i < 35; i++) raw(c, i, Y.code + 2 + (i - 27) * 19.6, 13.6);
    raw(c, 36, Y.h2c, 15);
    c.restore();
  }
  if (on && y < WH) {
    const a = at(t, 2.5, 2.7, lin), g = c.createLinearGradient(0, y - 90, 0, y);
    g.addColorStop(0, css(OR, 0));
    g.addColorStop(1, css(OR, 0.1 * a));
    c.fillStyle = g;
    c.fillRect(SIDE, y - 90, WW, 90);
    c.fillStyle = css(OR, a);
    c.fillRect(SIDE, y - 1, WW, 2);
  }
}
var BORD = mix(P.surface, [255, 255, 255], 0.08);
var NQ = { B: 0, G: 0.08, C: 0.17, S: 0.29, Q: 0.33, M: 0.42, R: 0.47, F: 0.55 };
function reader(c, t) {
  const line = (yy, f, dy = 8) => {
    const t0 = met(yy + 8), q = at(t, t0, t0 + 0.5), k = at(t, t0 + 0.1, t0 + 0.7, lin);
    c.save();
    c.translate(0, (1 - q) * dy);
    f(mix(OR, P.fg, k));
    c.restore();
  };
  line(Y.h1, (col) => T(c, "Ingest pipeline", COL, Y.h1, { f: "semi", size: 30, col }));
  line(Y.p1, (col) => T(c, SRC[2], COL, Y.p1, { size: 16, col }));
  {
    const t0 = met(Y.dia + 20) + 0.12;
    c.save();
    c.translate(COL, Y.dia);
    const h = 156.5, box2 = at(t, t0 - 0.15, t0 + 0.1, lin);
    rr(c, 0, 0, CW, h, 8, css(P.code_bg, box2), css(P.code_border, box2));
    for (const [a, b, l] of ED) edge(c, P, ND[a], ND[b], l, at(t, t0 + NQ[b] - 0.02, t0 + NQ[b] + 0.34, sine));
    for (const id2 in ND) {
      const n = ND[id2], a = t0 + NQ[id2], q = at(t, a, a + 0.5), k = at(t, a + 0.15, a + 0.75, lin);
      if (q <= 0) continue;
      const s = lerp(0.72, 1, q);
      c.save();
      c.globalAlpha *= clamp(q * 1.6);
      shape(c, P, n, n.x, n.y, n.w * s, n.h * s, 1, mix(OR, BORD, k), 1, 1);
      T(c, n.t, n.x, n.y + (n.ty || 0), { f: "mono", size: 10.6 * s, col: P.fg, al: "center" });
      c.restore();
    }
    c.restore();
  }
  line(Y.h2a, (col) => T(c, "Retry policy", COL, Y.h2a, { f: "semi", size: 24, col }));
  line(Y.p2, () => para(c, P, RETRY, COL, Y.p2, 900, 16, 24));
  {
    const t0 = met(Y.math), ga = [0, 1, 2, 3, 4].map((i) => at(t, t0 + i * 0.07, t0 + i * 0.07 + 0.35, lin)), q = at(t, t0, t0 + 0.7);
    c.save();
    c.translate(0, (1 - q) * 9);
    formula(c, P, COL + CW / 2, Y.math, 17.3, { ga });
    c.restore();
  }
  line(Y.p3, (col) => T(c, SRC[23], COL, Y.p3, { size: 16, col }));
  line(Y.h2b, (col) => T(c, "Range check", COL, Y.h2b, { f: "semi", size: 24, col }));
  {
    const t0 = met(Y.code + 8);
    c.save();
    c.globalAlpha *= at(t, t0, t0 + 0.3, lin);
    codeBox(c, P, COL, Y.code);
    c.restore();
    if (t > 90) CODE.forEach((_, i) => codeLine(c, P, i, COL + 15, Y.code + 22 + i * 19.6));
    else CODE.forEach((ln, i) => {
      const yy = Y.code + 22 + i * 19.6, a = met(yy);
      let j = 0;
      for (const [s, k] of ln) {
        const to = k === "fg" ? P.fg : k ? P.syntax[k] : P.syntax.punctuation;
        for (const ch of s) {
          if (ch !== " ") T(c, ch, COL + 15 + j * 8.16, yy, { f: "mono", size: 13.6, col: mix(P.syntax.string, to, at(t, a + j * 6e-3, a + 0.22 + j * 6e-3, sine)) });
          j++;
        }
      }
    });
  }
  line(Y.h2c, (col) => T(c, "Failure modes", COL, Y.h2c, { f: "semi", size: 24, col }));
}
var M0 = 7.55;
var MS = 0.9;
var MX = 45;
var MY = 238;
var PICK = [9.75, 10.3];
var MO = 11.25;
var NT = { "ingest.md": M0 + 0.5, design: M0 + 0.72, "api.md": M0 + 0.86, "storage.md": M0 + 0.88, "tide-model.md": M0 + 0.94, root: M0 + 1, data: M0 + 1.16, notes: M0 + 1.2, reading: M0 + 1.24, readme: M0 + 1.28 };
var BACK = /* @__PURE__ */ new Set(["ingest.md", "design"]);
var node = (id2) => [MX + MAP[id2].x * MS, MY + MAP[id2].y * MS, NW * MS, NH * MS];
var selAt = (t) => 1 + at(t, PICK[0], PICK[0] + 0.22) + at(t, PICK[1], PICK[1] + 0.22);
function nodes(c, t, hide) {
  c.save();
  c.translate(MX, MY);
  c.scale(MS, MS);
  for (const id2 in MAP) {
    const n = MAP[id2];
    if (!n.up) continue;
    const back = BACK.has(id2), t1 = back ? NT[n.up] : NT[id2], q = at(t, t1 - 0.24, t1 + 0.1, sine);
    if (q <= 0) continue;
    const u = MAP[n.up], a2 = u.x + NW, b = u.y + NH / 2, x = n.x, y2 = n.y + NH / 2, m = (a2 + x) / 2;
    c.beginPath();
    for (let i = 0; i <= 48; i++) {
      const g = i / 48 * q, v = back ? 1 - g : g, w = 1 - v, X = w ** 3 * a2 + 3 * w * w * v * m + 3 * w * v * v * m + v ** 3 * x, Yy = w ** 3 * b + 3 * w * w * v * b + 3 * w * v * v * y2 + v ** 3 * y2;
      i ? c.lineTo(X, Yy) : c.moveTo(X, Yy);
    }
    c.strokeStyle = css(P.subtle);
    c.lineWidth = 1.5;
    c.stroke();
  }
  for (const id2 in MAP) {
    const n = MAP[id2], q = at(t, NT[id2], NT[id2] + 0.4);
    if (q <= 0 || id2 === hide) continue;
    const s = lerp(0.86, 1, q);
    c.save();
    c.globalAlpha *= clamp(q * 1.6);
    c.translate(n.x + NW / 2, n.y + NH / 2);
    c.scale(s, s);
    c.translate(-NW / 2, -NH / 2);
    rr(c, 0, 0, NW, NH, 8, css(n.root ? P.accent : P.surface), css(n.root || n.fold ? P.accent : P.subtle));
    T(c, n.t, NW / 2, NH / 2, { size: 14.4, col: n.root ? P.bg : P.fg, al: "center" });
    if (n.open || n.fold) icon(c, n.fold ? IC.right : IC.down, NW - 13, NH / 2, 14, n.root ? P.bg : n.fold ? P.accent : P.muted);
    c.restore();
  }
  const y = lerp(MAP["ingest.md"].y, MAP["tide-model.md"].y, (selAt(t) - 1) / 2), a = at(t, M0 + 0.5, M0 + 0.65, lin);
  if (a > 0 && hide !== "tide-model.md") rr(c, MAP["ingest.md"].x - 1.5, y - 1.5, NW + 3, NH + 3, 9.5, null, css(OR, a), 2.8);
  c.restore();
}
function mapView(c, t) {
  const into = at(t, M0, M0 + 0.62, io), dive = at(t, MO, MO + 0.6, io), pan = at(t, M0 + 0.35, M0 + 0.95) * (1 - at(t, MO, MO + 0.4, io)), px = lerp(WW + 10, 900, pan), left = SIDE * (1 - at(t, M0, M0 + 0.55, io) + at(t, MO + 0.05, MO + 0.6, io));
  nodes(c, t, dive > 0 ? "tide-model.md" : into < 1 ? "ingest.md" : "");
  {
    const a = at(t, M0 + 0.9, M0 + 1.3) * (1 - at(t, MO, MO + 0.2, lin));
    if (a > 0) {
      c.save();
      c.globalAlpha *= a;
      c.translate(0, (1 - a) * 10);
      rr(c, 295, 750, 310, 34, 10, css(P.surface_alt), css(P.code_border));
      const press = clamp(1 - Math.abs(t - PICK[0] - 0.05) * 9) + clamp(1 - Math.abs(t - PICK[1] - 0.05) * 9), ent = clamp(1 - Math.abs(t - MO + 0.04) * 9);
      rr(c, 307, 758, 52, 18, 5, css(mix([62, 67, 77], OR, press * 0.8)));
      T(c, "\u2190\u2191\u2192\u2193", 333, 767, { size: 11.4, col: P.fg, al: "center" });
      T(c, "move", 365, 767, { size: 11.4, col: P.subtle });
      rr(c, 405, 758, 40, 18, 5, css(mix([62, 67, 77], OR, ent * 0.8)));
      T(c, "Enter", 425, 767, { size: 11.4, col: P.fg, al: "center" });
      T(c, "open", 451, 767, { size: 11.4, col: P.subtle });
      c.fillStyle = css(P.rule);
      c.fillRect(494, 759, 1, 16);
      [IC.scan, IC.minus, IC.plus].forEach((g, i) => icon(c, g, 516 + i * 32, 767, 14, P.muted));
      c.restore();
    }
  }
  if (pan > 0) {
    c.save();
    c.fillStyle = css(P.sidebar);
    c.fillRect(px, HEAD, 400, WH);
    c.fillStyle = css(P.rule);
    c.fillRect(px, HEAD, 1, WH);
    c.beginPath();
    c.rect(px, HEAD, 400, WH);
    c.clip();
    const s = selAt(t) - 1, names = ["ingest.md", "storage.md", "tide-model.md"];
    names.forEach((n, i) => {
      const d = i - s;
      if (Math.abs(d) >= 0.98) return;
      const a = clamp(1 - Math.abs(d) * 1.6);
      c.save();
      c.globalAlpha *= a;
      c.translate(0, d * 46);
      T(c, n, px + 18, 61, { size: 13, col: P.fg });
      T(c, "~/notes/tidepool/design/" + n, px + 18, 88, { size: 11.6, col: P.muted });
      preview(c, P, n, px + 18, 108);
      c.restore();
    });
    icon(c, IC.x, px + 359, 52, 13, P.muted);
    c.restore();
  }
  if (into < 1) {
    const [nx, ny, nw, nh] = node("ingest.md"), x = lerp(SIDE, nx, into), y = lerp(HEAD, ny, into), w = lerp(WW - SIDE, nw, into), h = lerp(WH - HEAD, nh, into);
    rr(c, x, y, w, h, 8 * into, css(mix(P.bg, P.surface, into)), css(OR, into), lerp(1, 2.5, into));
    c.save();
    c.beginPath();
    c.roundRect(x, y, w, h, 8 * into);
    c.clip();
    c.globalAlpha *= 1 - at(into, 0.3, 0.85, lin);
    const k = w / (WW - SIDE);
    c.translate(x, y);
    c.scale(k, k);
    c.translate(-SIDE, -HEAD);
    reader(c, 99);
    c.restore();
    T(c, "ingest.md", x + w / 2, y + h / 2, { size: 13, col: P.fg, al: "center", a: at(into, 0.75, 1, lin) });
  }
  if (dive > 0) {
    const [nx, ny, nw, nh] = node("tide-model.md"), x = lerp(nx, SIDE, dive), y = lerp(ny, HEAD, dive), w = lerp(nw, WW - SIDE, dive), h = lerp(nh, WH - HEAD, dive);
    rr(c, x, y, w, h, 8 * (1 - dive), css(mix(P.surface, P.bg, dive)), css(OR, 1 - dive), 2.5);
    T(c, "tide-model.md", x + w / 2, y + h / 2, { size: 13, col: P.fg, al: "center", a: 1 - at(dive, 0, 0.3, lin) });
    c.save();
    c.beginPath();
    c.rect(x, y, w, h);
    c.clip();
    c.globalAlpha *= at(dive, 0.3, 0.85, lin);
    const k = w / (WW - SIDE);
    c.translate(x, y);
    c.scale(k, k);
    c.translate(-SIDE, -HEAD);
    tide(c, P);
    c.restore();
  }
}
var S0 = 12.4;
var SK = (i) => 12.85 + i * 0.1;
var MOVE = [14.55, 14.82, 15.09, 15.36];
var SO = 16.05;
function searchView(c, t) {
  const q = at(t, S0, S0 + 0.3), leave = at(t, SO, SO + 0.16, lin);
  if (q < 1) tide(c, P);
  if (leave > 0) readmeOpen(c, t);
  if (leave >= 1) return;
  c.save();
  c.globalAlpha *= clamp(q * 1.3);
  if (q < 1) {
    c.fillStyle = css(P.bg);
    c.fillRect(SIDE, HEAD, WW, WH);
  }
  c.globalAlpha *= 1 - leave;
  c.translate(0, (1 - q) * -10);
  const sel = MOVE.reduce((s, m) => s + at(t, m, m + 0.2), 0);
  search(c, P, { typed: Math.max(0, Math.min(5, Math.floor((t - SK(0)) / 0.1) + 1)), caret: t < SK(4) + 0.2 || t % 0.9 < 0.6, come: (i) => at(t, SK(2) + 0.08 + i * 0.06, SK(2) + 0.5 + i * 0.06), sel, selA: at(t, SK(4) + 0.15, SK(4) + 0.35, lin), count: at(t, SK(4), SK(4) + 0.2, lin), gone: t > SO ? 1 : 0 });
  c.restore();
}
function matched(c, t) {
  const e = at(t, SO, SO + 0.5, io);
  if (t <= SO || e >= 1) return;
  const [s] = WEEK[0], S = 12.95, x0 = 352 + 6 * S * 0.6, x = lerp(x0, 392, e), y = lerp(603.5, 736, e);
  c.fillStyle = css(P.match_current_bg);
  c.fillRect(x - 2 * e, y - lerp(9, 11, e), lerp(5 * S * 0.6, 42, e), lerp(18, 22, e));
  T(c, s, x, y, { f: "mono", size: S, col: P.fg, a: 1 - at(e, 0.25, 0.65, lin) });
  T(c, s, x, y, { size: 16, col: P.fg, a: at(e, 0.3, 0.7, lin) });
}
function readmeOpen(c, t) {
  const e = at(t, SO, SO + 0.5, io), hit = 1 - at(t, SO + 0.8, SO + 1.2, lin);
  c.save();
  c.globalAlpha *= at(t, SO + 0.22, SO + 0.55, lin);
  readme(c, P, { week: e >= 1 ? 1 : 0, hit });
  c.restore();
  if (e < 1) matched(c, t);
}
function state(t) {
  const o = at(t, OPEN, OPEN + 0.5, io), m = at(t, M0, M0 + 0.55, io), d = at(t, MO + 0.05, MO + 0.6, io), r = at(t, SO, SO + 0.4, io), mapOn = t >= M0 && t < MO + 0.6;
  const f = t < OPEN + 0.2 ? "README.md" : t < MO + 0.3 ? "ingest.md" : t < SO + 0.15 ? "tide-model.md" : "README.md", D = at(t, OPEN, OPEN + 0.5, io);
  const yi = treeY("ingest.md", D), yt = treeY("tide-model.md", 1), yr = treeY("README.md", D), y = t < MO ? lerp(yr, yi, o) : lerp(lerp(yi, yt, d), yr, r);
  return { tabs: [{ t: "README.md", q: 1, on: 1 - o + r }, { t: "ingest.md", q: o, on: o * (1 - d) }, { t: "tide-model.md", q: at(t, MO + 0.05, MO + 0.5, io), on: d * (1 - r) }], design: D, sel: [y, 1], side: mapOn ? 1 - m + d : 1, view: mapOn ? 2 * (m - d) : 0, crumbs: mapOn ? m * (1 - d) : 0, title: f };
}
function live(c, t) {
  chrome(c, P, state(t), () => {
    if (t < OPEN + 0.5) readme(c, P);
    else if (t < M0) reading(c, t);
    else if (t < MO + 0.6) mapView(c, t);
    else if (t < S0) tide(c, P);
    else if (t < SO + 0.55) searchView(c, t);
    else readmeOpen(c, t);
    if (t < OPEN) footer(c, P, 142);
    else if (t > OPEN + 0.5 && t < M0) footer(c, P, 146, at(t, 6.4, 6.8, lin));
    else if (t > SO + 0.5) footer(c, P, 142, at(t, SO + 0.5, SO + 0.8, lin));
  });
  if (t < OPEN + 0.5) palette(c, t);
}
var END = { tabs: [{ t: "README.md", q: 1, on: 1 }, { t: "ingest.md", q: 1, on: 0 }, { t: "tide-model.md", q: 1, on: 0 }], design: 1, sel: [treeY("README.md", 1), 1], title: "README.md" };
var START = { tabs: [{ t: "README.md", q: 1, on: 1 }], design: 0, sel: [treeY("README.md", 0), 1], title: "README.md" };
var still = (c, p, s) => chrome(c, p, s, () => {
  readme(c, p);
  footer(c, p, 142);
});
var WIPE = [["catppuccin-latte", "Catppuccin Latte", 17.5, 0.5], ["NORD", "Nord", 18.1, 0.45], ["SOLARIZED_LIGHT", "Solarized Light", 18.6, 0.4], ["rose-pine", "Ros\xE9 Pine", 19, 0.36], ["DRACULA", "Dracula", 19.36, 0.34]];
var OUT = 19.7;
function wipes(c, t) {
  still(c, P, END);
  const lean = 190;
  for (const [k, , a, d] of WIPE) {
    const e = at(t, a, a + d, sine);
    if (e <= 0) break;
    const x = lerp(-lean, WW + 8, e), p = PAL[k];
    if (e < 1) {
      c.save();
      c.beginPath();
      c.moveTo(-10, -10);
      c.lineTo(x + lean, -10);
      c.lineTo(x, WH + 10);
      c.lineTo(-10, WH + 10);
      c.closePath();
      c.clip();
      still(c, p, END);
      c.restore();
      c.beginPath();
      c.moveTo(x + lean, -10);
      c.lineTo(x, WH + 10);
      c.strokeStyle = css(p.accent);
      c.lineWidth = 5;
      c.stroke();
    } else still(c, p, END);
  }
  WIPE.forEach(([k, name2, a, d], i) => {
    const b = i < 4 ? WIPE[i + 1][2] + 0.1 : OUT + 0.15, q = at(t, a + 0.1, a + 0.3) * (1 - at(t, b, b + 0.1, lin));
    if (q <= 0) return;
    const p = PAL[k], w = W(c, name2, "med", 14) + 30;
    rr(c, 782 - w / 2, 48 - (1 - q) * 8, w, 32, 16, css(p.surface_alt, q), css(p.code_border, q));
    T(c, name2, 782, 64 - (1 - q) * 8, { f: "med", size: 14, col: p.fg, al: "center", a: q });
  });
}
var tiles = /* @__PURE__ */ new Map();
var TR = 0.75;
function tile(k) {
  let v = tiles.get(k);
  if (!v) {
    v = makeCanvas(WW * TR, WH * TR);
    tiles.set(k, v);
    const c = v.getContext("2d");
    c.scale(TR, TR);
    still(c, PAL[k], k === "DRACULA" ? END : START);
  }
  return v;
}
function wall(c, t, cam, k) {
  const ring = at(t, 21.35, 21.6) * (1 - at(t, 22.3, 22.7, lin)), vw = 640 / cam.z, vh = 400 / cam.z;
  for (const n of TILES) {
    if (Math.abs(n.x + 640 - cam.x) > vw + 660 || Math.abs(n.y + 400 - cam.y) > vh + 420) continue;
    c.save();
    c.translate(n.x, n.y);
    const r = 14, far = Math.hypot(n.i - 3, n.j - 2), q = n.k === "DRACULA" ? 1 : at(t, OUT + 0.15 + far * 0.07, OUT + 0.65 + far * 0.07);
    c.globalAlpha *= clamp(q * 1.4);
    c.translate(640, 400);
    const s = lerp(0.86, 1, q);
    c.scale(s, s);
    c.translate(-640, -400);
    const round = clamp((1 / cam.z - 1) * 6) * r;
    c.save();
    c.beginPath();
    c.roundRect(0, 0, WW, WH, round);
    c.clip();
    if (cam.z * k / 1 > TR) still(c, PAL[n.k], n.k === "DRACULA" ? END : START);
    else {
      c.imageSmoothingQuality = "high";
      c.drawImage(tile(n.k), 0, 0, WW, WH);
    }
    c.restore();
    if (n === HOME && ring > 0) rr(c, -20, -20, WW + 40, WH + 40, 30, null, css(OR, ring), 16);
    c.restore();
  }
}
function renderFrame(ctx, time) {
  const c = ctx.canvas, k = ctx.width / WW, t = time, cam = camera(t);
  c.save();
  c.fillStyle = "#17191e";
  c.fillRect(0, 0, ctx.width, ctx.height);
  c.scale(k, k);
  c.translate(640, 400);
  c.scale(cam.z, cam.z);
  c.translate(-cam.x, -cam.y);
  if (t < WIPE[0][2]) live(c, t);
  else if (t < OUT) wipes(c, t);
  else wall(c, t, cam, k);
  c.restore();
}

// ../../../../../../tmp/mg/mografy/node_modules/mografy/lib/node_modules/@mografy/runtime/dist/math.js
var clamp2 = (n, min = 0, max = 1) => Math.min(max, Math.max(min, n));
var ease = Object.freeze({
  linear: (p) => p,
  inQuad: (p) => p * p,
  outCubic: (p) => 1 - (1 - p) ** 3,
  inOutCubic: (p) => p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2,
  outExpo: (p) => p === 1 ? 1 : 1 - 2 ** (-10 * p),
  /** Softer landings than outCubic: the house default for entrances and moves. */
  outQuart: (p) => 1 - (1 - p) ** 4,
  /** Word and letter rises. */
  outQuint: (p) => 1 - (1 - p) ** 5,
  inOutQuart: (p) => p < 0.5 ? 8 * p ** 4 : 1 - (-2 * p + 2) ** 4 / 2,
  /** Gentle, symmetric: loops, breathing, slow drifts. */
  inOutSine: (p) => 0.5 - 0.5 * Math.cos(Math.PI * p)
});

// ../../../../../../tmp/mg/mografy/node_modules/mografy/lib/node_modules/@mografy/runtime/dist/motion.js
function springEase(stiffness = 6, damping = 1) {
  const x = (u) => {
    if (damping >= 1)
      return 1 - (1 + u) * Math.exp(-u);
    const wd = Math.sqrt(1 - damping * damping);
    return 1 - Math.exp(-damping * u) * (Math.cos(wd * u) + damping / wd * Math.sin(wd * u));
  };
  const end = x(stiffness);
  return (p) => p <= 0 ? 0 : p >= 1 ? 1 : x(stiffness * p) / end;
}
var springs = Object.freeze({ out: springEase(5.5, 1), pop: springEase(7.5, 0.8), camera: springEase(6.5, 1), cursor: springEase(6, 1) });

// ../../../../../../tmp/mg/mografy/node_modules/mografy/lib/node_modules/@mografy/runtime/dist/colors.js
var COLOR_PROPS = /* @__PURE__ */ new Set(["fillStyle", "strokeStyle", "shadowColor"]);
var GRADIENTS = /* @__PURE__ */ new Set(["createLinearGradient", "createRadialGradient", "createConicGradient"]);
function swappedGradient(target, key, swap) {
  if (!swap || typeof key !== "string" || !GRADIENTS.has(key))
    return void 0;
  const make = target[key].bind(target);
  return (...args) => {
    const gradient = make(...args), add = gradient.addColorStop.bind(gradient);
    gradient.addColorStop = (offset, color) => add(offset, swap.apply(color));
    return gradient;
  };
}

// ../../../../../../tmp/mg/mografy/node_modules/mografy/lib/node_modules/@mografy/runtime/dist/film.js
var FILM_FRAME = /* @__PURE__ */ Symbol.for("mografy.filmFrame");
var native = (t) => "withCanvas" in t ? t.canvas : t;
function filmFrame(c, width, height, base = new DOMMatrix([c.canvas.width / width, 0, 0, c.canvas.height / height, 0, 0])) {
  const frame = { base, inverse: base.inverse(), width, height, hidden: false, effects: false };
  c[FILM_FRAME] = frame;
  return frame;
}
function frameOf(c) {
  const tagged = c[FILM_FRAME];
  if (tagged)
    return tagged;
  const identity = new DOMMatrix();
  return { base: identity, inverse: identity, width: c.canvas.width, height: c.canvas.height, hidden: false, effects: false };
}
function deviceTransform(t) {
  const c = native(t), f = frameOf(c), m = c.getTransform();
  return f.hidden ? f.base.multiply(m) : m;
}
function devScale(t) {
  const m = deviceTransform(t);
  return Math.sqrt(Math.abs(m.a * m.d - m.b * m.c)) || 1;
}
function setDevice(c, f, m) {
  c.setTransform(f.hidden ? f.inverse.multiply(m) : m);
}
var frameScale = (f) => Math.sqrt(Math.abs(f.base.a * f.base.d - f.base.b * f.base.c)) || 1;
var pool = /* @__PURE__ */ new Map();
function buffer(name2, width, height) {
  const w = Math.max(1, Math.ceil(width)), h = Math.max(1, Math.ceil(height)), key = `${name2} ${w}\xD7${h}`;
  let b = pool.get(key);
  if (!b) {
    b = new OffscreenCanvas(w, h);
    pool.set(key, b);
    if (pool.size > 64)
      for (const old of pool.keys()) {
        if (old === key)
          continue;
        pool.delete(old);
        if (pool.size <= 48)
          break;
      }
  } else {
    pool.delete(key);
    pool.set(key, b);
  }
  const x = b.getContext("2d");
  x.reset();
  return b;
}
var EFFECT_PROPS = /* @__PURE__ */ new Set(["shadowBlur", "shadowOffsetX", "shadowOffsetY"]);
var scaleLengths = (value, k) => value === "none" ? value : value.replace(/(-?\d*\.?\d+(?:e[-+]?\d+)?)px/gi, (_, n) => `${Number(n) * k}px`);
function filmUnits(x, k, swap) {
  return new Proxy(x, {
    get(target, key) {
      const gradient = swappedGradient(target, key, swap);
      if (gradient)
        return gradient;
      const value = Reflect.get(target, key, target);
      if (EFFECT_PROPS.has(String(key)))
        return Number(value) / k;
      if (key === "filter")
        return scaleLengths(String(value), 1 / k);
      return typeof value === "function" ? value.bind(target) : value;
    },
    set(target, key, value) {
      const next = EFFECT_PROPS.has(String(key)) ? Number(value) * k : key === "filter" ? scaleLengths(String(value), k) : swap && COLOR_PROPS.has(String(key)) ? swap.apply(value) : value;
      return Reflect.set(target, key, next, target);
    }
  });
}
function frameLayer(c, name2, res, bounds, margin = 0, alloc = (w, h) => buffer(name2, w, h)) {
  const f = frameOf(c), d = deviceTransform(c);
  const corners = (m, [x, y, w2, h2]) => [[x, y], [x + w2, y], [x, y + h2], [x + w2, y + h2]].map(([px, py]) => m.transformPoint({ x: px, y: py }));
  const box2 = (pts, grow) => {
    const xs = pts.map((p) => p.x), ys = pts.map((p) => p.y);
    return [Math.min(...xs) - grow, Math.min(...ys) - grow, Math.max(...xs) + grow, Math.max(...ys) + grow];
  };
  const full = box2(corners(f.base, [0, 0, f.width, f.height]), 0);
  let [x0, y0, x1, y1] = bounds ? box2(corners(d, bounds), margin) : full;
  x0 = Math.floor(Math.max(x0, full[0]));
  y0 = Math.floor(Math.max(y0, full[1]));
  x1 = Math.ceil(Math.min(x1, full[2]));
  y1 = Math.ceil(Math.min(y1, full[3]));
  const w = Math.max(1, x1 - x0), h = Math.max(1, y1 - y0);
  const canvas = alloc(w * res, h * res), raw2 = canvas.getContext("2d");
  const toLayer = new DOMMatrix([res, 0, 0, res, -x0 * res, -y0 * res]);
  raw2.setTransform(toLayer.multiply(d));
  const tag = filmFrame(raw2, f.width, f.height, toLayer.multiply(f.base));
  tag.effects = true;
  tag.swap = f.swap;
  return { canvas, ctx: filmUnits(raw2, frameScale(tag), f.swap), frame: f, rect: [x0, y0, w, h], res };
}
function composite(c, canvas, l, alpha, mode = "source-over") {
  const f = l.frame, [x, y, w, h] = l.rect;
  c.save();
  try {
    setDevice(c, f, new DOMMatrix());
    c.globalAlpha *= clamp2(alpha);
    c.globalCompositeOperation = mode;
    c.filter = "none";
    c.shadowColor = "transparent";
    c.imageSmoothingEnabled = true;
    c.imageSmoothingQuality = l.res < 1 ? "low" : "high";
    c.drawImage(canvas, 0, 0, canvas.width, canvas.height, x, y, w, h);
  } finally {
    c.restore();
  }
}
function layer(t, name2, alpha, draw, o = {}) {
  const c = native(t);
  if (alpha <= 1e-3)
    return;
  if (alpha >= 0.999 && !o.mode && (o.res ?? 1) === 1) {
    c.save();
    try {
      draw(c);
    } finally {
      c.restore();
    }
    return;
  }
  const l = frameLayer(c, `layer:${name2}`, o.res ?? 1, o.bounds, 2);
  draw(l.ctx);
  composite(c, l.canvas, l, alpha, o.mode);
}
var stills = /* @__PURE__ */ new WeakMap();
function cached(t, name2, key, draw, o = {}) {
  const c = native(t), alpha = o.alpha ?? 1;
  if (alpha <= 1e-3)
    return;
  const f = frameOf(c), d = deviceTransform(c), res = o.res ?? 1;
  const full = [key, f.base, d, f.width, f.height, c.canvas.width, c.canvas.height, res, o.bounds?.join(",") ?? ""].map(String).join("|");
  let parts = stills.get(c.canvas);
  if (!parts) {
    parts = /* @__PURE__ */ new Map();
    stills.set(c.canvas, parts);
  }
  let part = parts.get(name2);
  if (!part || part.key !== full) {
    const old = part?.layer.canvas;
    const layer2 = frameLayer(c, `cached:${name2}`, res, o.bounds, 2, (w, h) => {
      const cw = Math.max(1, Math.ceil(w)), ch = Math.max(1, Math.ceil(h));
      if (old && old.width === cw && old.height === ch) {
        old.getContext("2d").reset();
        return old;
      }
      return new OffscreenCanvas(cw, ch);
    });
    draw(layer2.ctx);
    part = { key: full, layer: layer2 };
    parts.set(name2, part);
  }
  composite(c, part.layer.canvas, { ...part.layer, frame: f }, alpha, o.mode);
}
function blurLayer(t, name2, radius, draw, o = {}) {
  const c = native(t), f = frameOf(c), alpha = o.alpha ?? 1;
  if (alpha <= 1e-3)
    return;
  const px = radius * (o.frameUnits ? frameScale(f) : devScale(c));
  if (px < 0.3) {
    layer(c, name2, alpha, draw, { ...o.mode ? { mode: o.mode } : {}, ...o.bounds ? { bounds: o.bounds } : {} });
    return;
  }
  const res = o.res ?? (px > 48 ? 0.25 : px > 12 ? 0.5 : 1);
  const a = frameLayer(c, `blur:${name2}:a`, res, o.bounds, px * 3);
  draw(a.ctx);
  const b = buffer(`blur:${name2}:b`, a.canvas.width, a.canvas.height), bx = b.getContext("2d");
  bx.filter = `blur(${(px * res).toFixed(2)}px)`;
  bx.drawImage(a.canvas, 0, 0);
  composite(c, b, a, alpha, o.mode);
}

// ../../../../../../tmp/mg/mografy/node_modules/mografy/lib/node_modules/@mografy/core/dist/timeline-schema.js
var SEGMENT_MAX_DEPTH = 3;
var TRACK_KINDS = ["video", "audio", "anim"];
var TRACK_LAYOUTS = ["full", "tl", "tr", "bl", "br"];
var DEFAULT_VIDEO_TRACK = "v1";
var DEFAULT_AUDIO_TRACK = "a1";
var CAPTION_POSITIONS = ["bottom", "top"];
var CAPTION_SIZES = ["s", "m", "l"];
var DEFAULT_CAPTION_STYLE = { position: "bottom", size: "m", background: true, lines: 2 };
var CAPTION_TEXT_MAX = 500;
var COMPONENT_ID = /^[a-z0-9][a-z0-9-]{0,63}$/;
var isComponentId = (v) => typeof v === "string" && COMPONENT_ID.test(v);
var ID = /^[\w-]{1,64}$/;
var MAX_SECONDS = 3600;
var TIMELINE_LIMITS = { segments: 200, video: 200, audio: 200, tracks: 32, segmentLayers: 400, parts: 64, shy: 640, captions: 2e3 };
var HEX = /^#[\da-f]{6}$/i;
var isHexColour = (v) => typeof v === "string" && HEX.test(v);
var isRecord = (v) => typeof v === "object" && v !== null && !Array.isArray(v);
var num = (v) => typeof v === "number" && Number.isFinite(v) ? v : void 0;
var secs = (v) => {
  const n = num(v);
  return n === void 0 ? void 0 : Math.min(MAX_SECONDS, Math.max(0, n));
};
var name = (v) => typeof v === "string" && v.trim() ? v.trim().slice(0, 120) : void 0;
var isAssetPath = (v) => typeof v === "string" && /^assets\/[^\\:]+$/.test(v) && !v.split("/").includes("..") && !v.split("/").includes("");
function segmentDepths(segments) {
  const byId = new Map(segments.map((s) => [s.id, s])), depth = /* @__PURE__ */ new Map();
  const walk = (id2, seen) => {
    if (depth.has(id2))
      return depth.get(id2);
    const s = byId.get(id2);
    if (!s)
      return NaN;
    if (seen.has(id2))
      return Infinity;
    seen.add(id2);
    const d = s.parent === void 0 ? 1 : 1 + walk(s.parent, seen);
    depth.set(id2, d);
    return d;
  };
  for (const s of segments)
    walk(s.id, /* @__PURE__ */ new Set());
  return depth;
}
var canHaveLayout = (track) => track.kind === "video" && track.id !== DEFAULT_VIDEO_TRACK;
function sortTracks(tracks) {
  return [...tracks].sort((a, b) => +(a.kind === "audio") - +(b.kind === "audio") || a.order - b.order || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}
function normalizeTimeline(input) {
  const raw2 = isRecord(input) ? input : {}, out2 = {};
  if (Array.isArray(raw2.shy)) {
    const shy = [...new Set(raw2.shy.filter((v) => typeof v === "string" && ID.test(v)))].slice(0, TIMELINE_LIMITS.shy);
    if (shy.length)
      out2.shy = shy;
  }
  if (Array.isArray(raw2.parts)) {
    const seen = /* @__PURE__ */ new Set();
    const parts = raw2.parts.flatMap((value) => {
      if (!isRecord(value) || typeof value.id !== "string" || !ID.test(value.id) || seen.has(value.id) || !isComponentId(value.component))
        return [];
      const start = secs(value.in), end = secs(value.out);
      if (start === void 0 || end === void 0 || !(end > start))
        return [];
      seen.add(value.id);
      return [{ id: value.id, component: value.component, name: name(value.name) ?? value.component, in: start, out: end }];
    }).slice(0, TIMELINE_LIMITS.parts);
    if (parts.length)
      out2.parts = parts;
  }
  if (Array.isArray(raw2.captions)) {
    const seen = /* @__PURE__ */ new Set();
    const captions = raw2.captions.flatMap((value) => {
      if (!isRecord(value) || typeof value.id !== "string" || !ID.test(value.id) || seen.has(value.id) || typeof value.text !== "string")
        return [];
      const text = value.text.trim().slice(0, CAPTION_TEXT_MAX), start = secs(value.in), end = secs(value.out);
      if (!text || start === void 0 || end === void 0 || !(end > start))
        return [];
      seen.add(value.id);
      return [{ id: value.id, text, in: start, out: end }];
    }).slice(0, TIMELINE_LIMITS.captions).sort((a, b) => a.in - b.in);
    if (captions.length)
      out2.captions = captions;
  }
  if (isRecord(raw2.captionStyle))
    out2.captionStyle = captionStyleOf(raw2.captionStyle);
  if (Array.isArray(raw2.segments)) {
    const seen = /* @__PURE__ */ new Set();
    let list = raw2.segments.flatMap((value) => {
      if (!isRecord(value) || typeof value.id !== "string" || !ID.test(value.id) || seen.has(value.id))
        return [];
      const start = secs(value.in), end = secs(value.out);
      if (start === void 0 || end === void 0 || !(end > start))
        return [];
      seen.add(value.id);
      const layers = Array.isArray(value.layers) ? [...new Set(value.layers.filter((l) => typeof l === "string" && ID.test(l)))].slice(0, TIMELINE_LIMITS.segmentLayers) : [];
      const s = { id: value.id, name: name(value.name) ?? value.id, layers, in: start, out: end };
      if (typeof value.parent === "string" && ID.test(value.parent) && value.parent !== value.id)
        s.parent = value.parent;
      if (value.fixed === true)
        s.fixed = true;
      if (isHexColour(value.colour))
        s.colour = value.colour;
      return [s];
    }).slice(0, TIMELINE_LIMITS.segments);
    const ids = new Set(list.map((s) => s.id));
    for (const s of list)
      if (s.parent !== void 0 && !ids.has(s.parent))
        delete s.parent;
    let depths = segmentDepths(list);
    for (const s of list)
      if (depths.get(s.id) === Infinity) {
        delete s.parent;
        depths = segmentDepths(list);
      }
    list = list.filter((s) => depths.get(s.id) <= SEGMENT_MAX_DEPTH);
    out2.segments = list;
  }
  if (Array.isArray(raw2.video)) {
    const seen = /* @__PURE__ */ new Set();
    out2.video = raw2.video.flatMap((value) => {
      if (!isRecord(value) || typeof value.id !== "string" || !ID.test(value.id) || seen.has(value.id) || !isAssetPath(value.file))
        return [];
      const from = secs(value.from) ?? 0, to = secs(value.to);
      if (to === void 0 || !(to > from))
        return [];
      seen.add(value.id);
      const volume = num(value.volume);
      return [{
        id: value.id,
        file: value.file,
        from,
        to,
        start: secs(value.start) ?? 0,
        volume: volume === void 0 ? 1 : Math.min(1, Math.max(0, volume)),
        track: typeof value.track === "string" && ID.test(value.track) ? value.track : DEFAULT_VIDEO_TRACK
      }];
    }).slice(0, TIMELINE_LIMITS.video);
  }
  if (Array.isArray(raw2.audio)) {
    const seen = /* @__PURE__ */ new Set();
    out2.audio = raw2.audio.flatMap((value) => {
      if (!isRecord(value) || typeof value.id !== "string" || !ID.test(value.id) || seen.has(value.id) || !isAssetPath(value.file))
        return [];
      const from = secs(value.from) ?? 0, to = secs(value.to);
      if (to === void 0 || !(to > from))
        return [];
      seen.add(value.id);
      const volume = num(value.volume);
      return [{
        id: value.id,
        file: value.file,
        from,
        to,
        start: secs(value.start) ?? 0,
        volume: volume === void 0 ? 1 : Math.min(1, Math.max(0, volume)),
        track: typeof value.track === "string" && ID.test(value.track) ? value.track : DEFAULT_AUDIO_TRACK
      }];
    }).slice(0, TIMELINE_LIMITS.audio);
  }
  if (Array.isArray(raw2.tracks)) {
    const seen = /* @__PURE__ */ new Set();
    const tracks = raw2.tracks.flatMap((value, i) => {
      if (!isRecord(value) || typeof value.id !== "string" || !ID.test(value.id) || seen.has(value.id))
        return [];
      if (!TRACK_KINDS.includes(value.kind))
        return [];
      seen.add(value.id);
      const t = { id: value.id, kind: value.kind, name: name(value.name) ?? value.id, order: num(value.order) ?? i };
      for (const key of ["hidden", "muted", "locked"])
        if (typeof value[key] === "boolean")
          t[key] = value[key];
      if (TRACK_LAYOUTS.includes(value.layout))
        t.layout = value.layout;
      if (Array.isArray(value.under) && t.id === DEFAULT_VIDEO_TRACK && t.kind === "video")
        t.under = [...new Set(value.under.filter((x) => typeof x === "string" && ID.test(x)))].slice(0, TIMELINE_LIMITS.segmentLayers);
      return [t];
    }).slice(0, TIMELINE_LIMITS.tracks);
    for (const t of tracks)
      if (t.layout !== void 0 && !canHaveLayout(t))
        delete t.layout;
    out2.tracks = tracks;
    const kind = new Map(tracks.map((t) => [t.id, t.kind]));
    const firstVideo = sortTracks(tracks).find((t) => t.kind === "video")?.id ?? DEFAULT_VIDEO_TRACK;
    for (const v of out2.video ?? []) {
      const k = kind.get(v.track);
      if (k !== void 0 && k !== "video")
        v.track = firstVideo;
    }
    if (out2.video)
      out2.video = out2.video.filter((v) => (kind.get(v.track) ?? "video") === "video");
    const music = musicTrack(tracks)?.id ?? DEFAULT_AUDIO_TRACK;
    for (const v of out2.audio ?? []) {
      const k = kind.get(v.track);
      if (k !== void 0 && k !== "audio")
        v.track = music;
    }
    if (out2.audio)
      out2.audio = out2.audio.filter((v) => (kind.get(v.track) ?? "audio") === "audio");
  }
  return out2;
}
function captionStyleOf(raw2) {
  const v = isRecord(raw2) ? raw2 : {}, d = DEFAULT_CAPTION_STYLE;
  return {
    position: CAPTION_POSITIONS.includes(v.position) ? v.position : d.position,
    size: CAPTION_SIZES.includes(v.size) ? v.size : d.size,
    background: typeof v.background === "boolean" ? v.background : d.background,
    lines: v.lines === 1 || v.lines === 2 ? v.lines : d.lines
  };
}
var firstTrack = (tracks, kind) => sortTracks(tracks ?? []).find((t) => t.kind === kind);
var animHidden = (tracks) => !!firstTrack(tracks, "anim")?.hidden;
var musicTrack = (tracks) => sortTracks(tracks ?? []).filter((t) => t.kind === "audio").at(-1);
var PIP_SCALE = 1 / 3;

// ../../../../../../tmp/mg/mografy/node_modules/mografy/lib/node_modules/@mografy/runtime/dist/timeline.js
var MOTIONS = ["none", "fade", "fade-up", "pop", "blur-in", "wipe"];
var MOTION = {
  none: { length: 0, curve: (p) => p },
  fade: { length: 0.4, curve: ease.outCubic, opacity: 0 },
  "fade-up": { length: 0.6, curve: springs.out, opacity: 0, y: 48 },
  pop: { length: 0.5, curve: springs.pop, opacity: 0, scale: 0.82 },
  "blur-in": { length: 0.7, curve: springs.out, opacity: 0, blur: 24 },
  wipe: { length: 0.6, curve: ease.inOutCubic, reveal: 0 }
};
var isMotion = (v) => typeof v === "string" && MOTIONS.includes(v);
var num2 = (v) => typeof v === "number" && Number.isFinite(v) ? v : void 0;
var id = /^[\w-]{1,64}$/;
function cleanEdits(input) {
  const raw2 = input && typeof input === "object" ? input : {}, out2 = {};
  if (raw2.layers && typeof raw2.layers === "object") {
    const layers = {};
    for (const [key, value] of Object.entries(raw2.layers)) {
      if (!id.test(key) || !value || typeof value !== "object")
        continue;
      const v = value, edit = {};
      if (typeof v.name === "string" && v.name.trim())
        edit.name = v.name.slice(0, 120);
      if (num2(v.in) !== void 0)
        edit.in = Math.max(0, num2(v.in));
      if (num2(v.out) !== void 0)
        edit.out = Math.max(0, num2(v.out));
      if (isMotion(v.enter))
        edit.enter = v.enter;
      if (isMotion(v.exit))
        edit.exit = v.exit;
      if (typeof v.hidden === "boolean")
        edit.hidden = v.hidden;
      if (typeof v.locked === "boolean")
        edit.locked = v.locked;
      if (typeof v.colour === "string" && /^#[\da-f]{6}$/i.test(v.colour))
        edit.colour = v.colour;
      if (Object.keys(edit).length)
        layers[key] = edit;
    }
    if (Object.keys(layers).length)
      out2.layers = layers;
  }
  if (Array.isArray(raw2.added)) {
    const added = raw2.added.filter((a) => !!a && typeof a === "object" && id.test(String(a.id)) && id.test(String(a.base))).map((a) => ({ id: a.id, base: a.base }));
    if (added.length)
      out2.added = added;
  }
  for (const key of ["removed", "order"]) {
    if (!Array.isArray(raw2[key]))
      continue;
    const list = [...new Set(raw2[key].filter((v) => typeof v === "string" && id.test(v)))];
    if (list.length)
      out2[key] = list;
  }
  if (Array.isArray(raw2.clips)) {
    const clips = raw2.clips.flatMap((c) => {
      if (!c || typeof c !== "object")
        return [];
      const v = c;
      if (!id.test(String(v.id)) || typeof v.file !== "string" || !/^[^/\\][^:]*\.mografy$/.test(v.file) || v.file.includes(".."))
        return [];
      const [start, x, y, w, h] = [num2(v.start), num2(v.x), num2(v.y), num2(v.w), num2(v.h)];
      if (start === void 0 || x === void 0 || y === void 0 || !w || !h || w <= 0 || h <= 0)
        return [];
      const clip = { id: String(v.id), file: v.file, start: Math.max(0, start), x, y, w, h };
      if (v.loop === true)
        clip.loop = true;
      if (v.hidden === true)
        clip.hidden = true;
      if (typeof v.name === "string" && v.name.trim())
        clip.name = v.name.slice(0, 120);
      return [clip];
    }).slice(0, 32);
    if (clips.length)
      out2.clips = clips;
  }
  if (Array.isArray(raw2.shots)) {
    const ends = raw2.shots.slice(0, 200).map(Number);
    if (ends.length && ends.every((e, i) => Number.isFinite(e) && e > 0 && e <= 3600 && (i === 0 || e > ends[i - 1])))
      out2.shots = ends;
  }
  const media = normalizeTimeline(raw2);
  if (media.shy?.length)
    out2.shy = media.shy;
  if (media.segments?.length)
    out2.segments = media.segments;
  if (media.video?.length)
    out2.video = media.video;
  if (media.audio?.length)
    out2.audio = media.audio;
  if (media.tracks?.length)
    out2.tracks = media.tracks;
  if (media.parts?.length)
    out2.parts = media.parts;
  if (media.captions?.length)
    out2.captions = media.captions;
  if (media.captionStyle)
    out2.captionStyle = media.captionStyle;
  return out2;
}
function layerPhases(l) {
  const length = Math.max(0, l.out - l.in);
  let enter = MOTION[l.enter].length, exit = MOTION[l.exit].length, k = 1;
  if (enter + exit > length) {
    k = enter + exit ? length / (enter + exit) : 1;
    enter *= k;
    exit *= k;
  }
  return { enter, exit, hold: Math.max(0, length - enter - exit), k };
}
function apply(look, motion, p) {
  const m = MOTION[motion], v = m.curve(clamp2(p));
  if (m.opacity !== void 0)
    look.opacity *= m.opacity + (1 - m.opacity) * clamp2(v);
  if (m.y !== void 0)
    look.y += m.y * (1 - v);
  if (m.scale !== void 0)
    look.scale *= m.scale + (1 - m.scale) * v;
  if (m.blur !== void 0)
    look.blur += m.blur * (1 - clamp2(v));
  if (m.reveal !== void 0)
    look.reveal = Math.min(look.reveal, m.reveal + (1 - m.reveal) * clamp2(v));
}
var SOLO = /* @__PURE__ */ Symbol.for("mografy.solo");
var DRAWN = /* @__PURE__ */ Symbol.for("mografy.drawn");
var VIDEO = /* @__PURE__ */ Symbol.for("mografy.video");
var videoBefore = (layerId) => {
  const hook = globalThis[VIDEO];
  if (hook?.pending && !hook.under.has(layerId))
    hook.draw();
};
var soloShows = (id2) => {
  const only = globalThis[SOLO];
  return !only || only.has(id2);
};
function timeline(declarations, edits2 = {}, options = {}) {
  const clean = cleanEdits(edits2), declared = /* @__PURE__ */ new Map();
  for (const d of declarations) {
    if (!id.test(d.id))
      throw new Error(`timeline: layer id "${d.id}" must be 1\u201364 letters, digits, _ or -`);
    if (declared.has(d.id))
      throw new Error(`timeline: two layers are called "${d.id}"`);
    if (!(d.out > d.in))
      throw new Error(`timeline: layer "${d.id}" ends at ${d.out}, before it starts (${d.in})`);
    declared.set(d.id, d);
  }
  const removed = new Set(clean.removed ?? []);
  const resolve = (layerId, d) => {
    const e = clean.layers?.[layerId] ?? {}, edited = [];
    const pick = (key, fallback) => {
      const value = e[key];
      if (value === void 0 || value === fallback)
        return fallback;
      edited.push(key);
      return value;
    };
    const copy = layerId !== d.id;
    const name2 = pick("name", copy ? `${d.name} copy` : d.name), enter = pick("enter", d.enter ?? "none"), exit = pick("exit", d.exit ?? "none");
    const hidden = pick("hidden", d.hidden ?? false);
    const colour = d.colour || e.colour ? pick("colour", d.colour ?? e.colour) : void 0;
    const locked = pick("locked", d.locked ?? false), pinned = d.locked && locked;
    let start = pinned ? d.in : pick("in", d.in), end = pinned ? d.out : pick("out", d.out);
    if (!(end > start)) {
      start = d.in;
      end = d.out;
      edited.splice(0, edited.length, ...edited.filter((k) => k !== "in" && k !== "out"));
    }
    return { id: layerId, base: d.id, name: name2, in: start, out: end, enter, exit, hidden, locked, colour, source: d.source, subtitles: d.subtitles ?? [], edited };
  };
  let list = declarations.filter((d) => !removed.has(d.id)).map((d) => resolve(d.id, d));
  for (const a of clean.added ?? []) {
    const base = declared.get(a.base);
    if (!base || declared.has(a.id) || removed.has(a.id) || list.some((l) => l.id === a.id))
      continue;
    const at2 = list.findIndex((l) => l.id === a.base);
    list.splice(at2 < 0 ? list.length : at2, 0, resolve(a.id, base));
  }
  if (clean.order?.length) {
    const rank = new Map(clean.order.map((v, i) => [v, i]));
    const ordered = list.filter((l) => rank.has(l.id)).sort((a, b) => rank.get(a.id) - rank.get(b.id));
    let next = 0;
    list = list.map((l) => rank.has(l.id) ? ordered[next++] : l);
  }
  Object.freeze(list);
  const byId = new Map(list.map((l) => [l.id, l]));
  const off = animHidden(clean.tracks);
  const look = (layerId, time) => {
    const l = byId.get(layerId);
    if (!l || off || l.hidden || time < l.in || time >= l.out || !soloShows(l.id))
      return null;
    const result = { opacity: 1, y: 0, scale: 1, blur: 0, reveal: 1, local: time - l.in, progress: clamp2((time - l.in) / (l.out - l.in)) };
    const ph = layerPhases(l);
    if (ph.enter > 0 && time < l.in + ph.enter)
      apply(result, l.enter, (time - l.in) / ph.enter);
    if (ph.exit > 0 && time > l.out - ph.exit)
      apply(result, l.exit, (l.out - time) / ph.exit);
    return result;
  };
  const ownTime = (layerId, time) => {
    const l = byId.get(layerId), d = l && declared.get(l.base);
    if (!l || !d || off || l.hidden || time < l.in || time >= l.out || !soloShows(l.id))
      return null;
    globalThis[DRAWN]?.push(l.id);
    videoBefore(l.id);
    return d.in + (time - l.in) * (d.out - d.in) / (l.out - l.in);
  };
  const size = options.size ?? [1920, 1080];
  return Object.freeze({
    time: ownTime,
    draw(target, time, draw, anchor = {}) {
      for (let i = list.length - 1; i >= 0; i--) {
        const l = list[i], fn = draw[l.base], own = ownTime(l.id, time), v = own === null ? null : look(l.id, time);
        if (!fn || own === null || !v || v.opacity <= 1e-3 || v.reveal <= 1e-3)
          continue;
        const plain = v.opacity >= 0.999 && v.reveal >= 0.999 && v.blur <= 0.3 && v.y === 0 && v.scale === 1;
        if (plain && declared.get(l.base)?.still)
          cached(target, `timeline:${l.id}`, "", (c) => fn(c, own, v));
        else if (plain) {
          const c = "withCanvas" in target ? target.canvas : target;
          c.save();
          try {
            fn(c, own, v);
          } finally {
            c.restore();
          }
        } else
          drawLayer(target, l, v, anchor[l.base] ?? [size[0] / 2, size[1] / 2], size, (c) => fn(c, own, v));
      }
    },
    each(target, base, time, fn, anchor) {
      for (let i = list.length - 1; i >= 0; i--) {
        const l = list[i];
        if (l.base !== base)
          continue;
        const own = ownTime(l.id, time), v = own === null ? null : look(l.id, time);
        if (own === null || !v || v.opacity <= 1e-3 || v.reveal <= 1e-3)
          continue;
        const plain = v.opacity >= 0.999 && v.reveal >= 0.999 && v.blur <= 0.3 && v.y === 0 && v.scale === 1;
        if (plain && declared.get(l.base)?.still)
          cached(target, `timeline:${l.id}`, "", (c) => fn(c, own, v));
        else if (plain) {
          const c = "withCanvas" in target ? target.canvas : target;
          c.save();
          try {
            fn(c, own, v);
          } finally {
            c.restore();
          }
        } else
          drawLayer(target, l, v, anchor ?? [size[0] / 2, size[1] / 2], size, (c) => fn(c, own, v));
      }
    },
    drawFrame(ctx, time, draw, anchor = {}) {
      for (let i = list.length - 1; i >= 0; i--) {
        const l = list[i], fn = draw[l.base], own = ownTime(l.id, time), v = own === null ? null : look(l.id, time);
        if (!fn || own === null || !v || v.opacity <= 1e-3 || v.reveal <= 1e-3)
          continue;
        const c = ctx.canvas, [ax, ay] = anchor[l.base] ?? [size[0] / 2, size[1] / 2];
        c.save();
        try {
          if (v.reveal < 1) {
            c.beginPath();
            c.rect(0, 0, size[0] * v.reveal, size[1]);
            c.clip();
          }
          if (v.y !== 0 || v.scale !== 1) {
            c.translate(ax, ay + v.y);
            c.scale(v.scale, v.scale);
            c.translate(-ax, -ay);
          }
          c.globalAlpha *= clamp2(v.opacity);
          fn(ctx, own, v);
        } finally {
          c.restore();
        }
      }
    },
    layers: list,
    meta: { file: options.file ?? "scenes/timeline.json", layers: list.map((l) => ({ ...l, edited: [...l.edited], subtitles: [...l.subtitles] })), edits: clean },
    get(layerId) {
      const l = byId.get(layerId);
      if (!l)
        throw new Error(`timeline: no layer "${layerId}"`);
      return l;
    },
    look,
    visible(time) {
      const out2 = [];
      for (let i = list.length - 1; i >= 0; i--) {
        const l = list[i], v = look(l.id, time);
        if (v && v.opacity > 1e-3 && v.reveal > 1e-3)
          out2.push({ layer: l, look: v });
      }
      return out2;
    }
  });
}
function drawLayer(t, l, look, anchor, size, draw) {
  const inner = (c) => {
    c.save();
    if (look.reveal < 1) {
      c.beginPath();
      c.rect(0, 0, size[0] * look.reveal, size[1]);
      c.clip();
    }
    c.translate(anchor[0], anchor[1] + look.y);
    c.scale(look.scale, look.scale);
    c.translate(-anchor[0], -anchor[1]);
    draw(c, look);
    c.restore();
  };
  if (look.blur > 0.3)
    blurLayer(t, `tl:${l.id}`, look.blur, inner, { alpha: look.opacity });
  else
    layer(t, `tl:${l.id}`, look.opacity, inner);
}
function shotEnds(shots2, ends) {
  if (!shots2 || !Array.isArray(ends) || ends.length !== shots2.length)
    return shots2;
  const next = ends.map(Number);
  if (next.some((e, i) => !Number.isFinite(e) || e <= (i ? next[i - 1] : 0)))
    return shots2;
  return shots2.map((shot, i) => {
    const start = i ? next[i - 1] : 0, end = next[i], out2 = { ...shot, end };
    if (shot.stop !== void 0)
      out2.stop = Math.min(end, Math.max(start, shot.stop));
    if (shot.settle !== void 0)
      out2.settle = Math.min(end, Math.max(start, shot.settle));
    return out2;
  });
}
var SHOT_COLOURS = ["#5fa37a", "#c2668a", "#5b9bd5", "#9a7bd0", "#d4a24c", "#4fb0a5", "#c98a5a", "#8a8f98"];
var FILM_COLOUR = SHOT_COLOURS[7];
var shotColour = (n) => SHOT_COLOURS[(Math.max(1, Math.floor(n)) - 1) % 7];
function shotSequence(shots2, duration, edits2 = {}, options = {}) {
  if (!shots2.length)
    return null;
  const declared = shots2.map((shot, i) => {
    const start = i ? shots2[i - 1].end : 0;
    return { id: `shot-${i + 1}`, name: shot.title || `Shot ${i + 1}`, in: start, out: Math.max(start + 1 / 30, Math.min(shot.end, duration)), colour: shotColour(i + 1), source: `shot ${i + 1}` };
  });
  const tl = timeline(declared, edits2, options);
  const index = new Map(declared.map((d, i) => [d.id, i]));
  const segments = tl.layers.filter((l) => !l.hidden).map((l) => ({ layer: l, shot: index.get(l.base), src: declared[index.get(l.base)] })).sort((a, b) => a.layer.in - b.layer.in);
  const end = segments.length ? Math.max(...segments.map((s) => s.layer.out)) : duration;
  const outShots = segments.map((s) => {
    const shot = shots2[s.shot], scale = (s.layer.out - s.layer.in) / (s.src.out - s.src.in);
    const move = (t) => Math.min(s.layer.out, s.layer.in + (t - s.src.in) * scale);
    return {
      end: s.layer.out,
      title: s.layer.name,
      ...shot.stop !== void 0 ? { stop: move(shot.stop) } : {},
      ...shot.settle !== void 0 ? { settle: move(shot.settle) } : {},
      ...shot.handoff !== void 0 ? { handoff: shot.handoff * scale } : {},
      ...shot.job !== void 0 ? { job: shot.job } : {},
      ...shot.items !== void 0 ? { items: shot.items } : {},
      ...shot.via !== void 0 ? { via: shot.via } : {},
      // What the export gates read: the smallest line of type, and the one long take.
      ...shot.type !== void 0 ? { type: shot.type } : {},
      ...shot.long ? { long: true } : {}
    };
  }).filter((shot, i, all) => i === 0 || shot.end > all[i - 1].end);
  return {
    duration: end,
    shots: outShots.length ? outShots : [{ end }],
    layers: { ...tl.meta, sequence: true },
    at(t) {
      let seg = segments.filter((s) => t >= s.layer.in && t < s.layer.out).at(-1);
      if (!seg && t >= end - 1e-6)
        seg = segments.at(-1);
      if (!seg)
        return null;
      const look = tl.look(seg.layer.id, Math.min(t, seg.layer.out - 1e-6)) ?? { opacity: 1, y: 0, scale: 1, blur: 0, reveal: 1, local: 0, progress: 1 };
      const p = clamp2((t - seg.layer.in) / (seg.layer.out - seg.layer.in));
      return { sceneTime: seg.src.in + p * (seg.src.out - seg.src.in), look, layer: seg.layer };
    }
  };
}
function drawShot(ctx, background, look, draw) {
  const c = ctx.canvas, w = ctx.width, h = ctx.height;
  c.save();
  if (look.reveal < 1) {
    c.beginPath();
    c.rect(0, 0, w * look.reveal, h);
    c.clip();
  }
  if (look.y !== 0 || look.scale !== 1) {
    c.translate(w / 2, h / 2 + look.y);
    c.scale(look.scale, look.scale);
    c.translate(-w / 2, -h / 2);
  }
  try {
    draw();
  } finally {
    c.restore();
  }
  const fade = 1 - clamp2(look.opacity);
  if (fade > 1e-3) {
    c.save();
    c.globalAlpha = fade;
    c.fillStyle = background;
    c.fillRect(0, 0, w, h);
    c.restore();
  }
}

// ../../../../../../tmp/mg/mografy/node_modules/mografy/lib/node_modules/@mografy/runtime/dist/captions.js
var SIZE = 0.045;
var FONT2 = '"Noto Sans TC", "PingFang TC", "Hiragino Sans", "Microsoft JhengHei", "Avenir Next", Figtree, system-ui, sans-serif';
function captionAt(captions, time) {
  let best;
  for (const c of Array.isArray(captions) ? captions : [])
    if (c && typeof c.text === "string" && Number.isFinite(c.in) && Number.isFinite(c.out) && time >= c.in - 1e-9 && time < c.out - 1e-9 && (!best || c.in >= best.in))
      best = c;
  return best;
}
var FADE = 0.15;
function captionAlpha(captions, c, time) {
  const fade = Math.min(FADE, (c.out - c.in) / 4), others = (Array.isArray(captions) ? captions : []).filter((o) => o && o !== c);
  if (!(fade > 0))
    return 1;
  const before = others.some((o) => o.out >= c.in - 0.05 && o.in < c.in), after = others.some((o) => o.in <= c.out + 0.05 && o.in > c.in);
  const k = Math.min(1, before ? 1 : (time - c.in) / fade + 0.12, after ? 1 : (c.out - time) / fade);
  return Math.max(0, k) ** 2 * (3 - 2 * Math.max(0, k));
}
function wrapCaption(text, max, lines, measure) {
  const out2 = [];
  for (const para2 of text.split("\n")) {
    const tokens = para2.match(/[⺀-鿿豈-﫿＀-￯][　-〿，．：；！？]*|\S+\s*|\s+/g) ?? [];
    let line = "";
    for (const token of tokens) {
      if (line && measure((line + token).trimEnd()) > max) {
        out2.push(line.trimEnd());
        line = token.trimStart();
      } else
        line += token;
    }
    out2.push(line.trimEnd());
  }
  if (out2.length <= lines)
    return out2;
  const kept = out2.slice(0, lines);
  let last = kept[lines - 1];
  while (last.length > 1 && measure(`${last}\u2026`) > max)
    last = last.slice(0, -1);
  kept[lines - 1] = `${last}\u2026`;
  return kept;
}
function drawCaptions(ctx, captions, style, time) {
  const live2 = ctx.captions;
  if (live2) {
    captions = live2.captions;
    style = live2.style;
  }
  const c = captionAt(captions, time);
  if (!c)
    return;
  const s = captionStyleOf(style), g = ctx.canvas, w = ctx.width, h = ctx.height;
  const size = Math.round(Math.min(w, h) * SIZE), lineHeight = size * 1.35, padX = size * 0.55;
  g.save();
  g.globalAlpha *= captionAlpha(captions, c, time);
  g.font = `500 ${size}px ${FONT2}`;
  g.textAlign = "center";
  g.textBaseline = "middle";
  const lines = wrapCaption(c.text, w * 0.84 - padX * 2, s.lines, (t) => g.measureText(t).width);
  const block = lines.length * lineHeight, margin = h * 0.075;
  const top = s.position === "top" ? margin : h - margin - block;
  lines.forEach((line, i) => {
    const y = top + lineHeight * (i + 0.5);
    if (s.background && line) {
      const lw = g.measureText(line).width + padX * 2, bh = lineHeight - 2;
      g.fillStyle = "rgba(0, 0, 0, .62)";
      g.beginPath();
      g.roundRect(w / 2 - lw / 2, y - bh / 2, lw, bh, size * 0.18);
      g.fill();
    }
    if (!s.background) {
      g.lineJoin = "round";
      g.lineWidth = size * 0.16;
      g.strokeStyle = "rgba(0, 0, 0, .75)";
      g.strokeText(line, w / 2, y);
    }
    g.fillStyle = "#ffffff";
    g.fillText(line, w / 2, y);
  });
  g.restore();
}

// mografy-entry:entry
var edits = {};
var shots = meta.layers ? [] : meta.shots ?? [];
var seq = shotSequence(shots, meta.duration, edits, { file: "scenes/timeline.json" });
var drawClips = () => {
};
var drawParts = () => {
};
var withParts = (m) => m;
var meta2 = withParts(seq ? { ...meta, duration: seq.duration, shots: seq.shots, layers: seq.layers } : meta.shots ? { ...meta, shots: shotEnds(meta.shots, edits.shots) } : meta);
function renderFrame2(ctx, time, params2) {
  if (!seq) {
    renderFrame(ctx, time, params2);
    drawParts(ctx, time);
    drawClips(ctx, time);
    drawCaptions(ctx, edits.captions, edits.captionStyle, time);
    return;
  }
  const f = seq.at(time);
  if (!f) {
    ctx.canvas.fillStyle = meta.background;
    ctx.canvas.fillRect(0, 0, ctx.width, ctx.height);
    drawParts(ctx, time);
    drawClips(ctx, time);
    drawCaptions(ctx, edits.captions, edits.captionStyle, time);
    return;
  }
  drawShot(ctx, meta.background, f.look, () => renderFrame(ctx, f.sceneTime, params2));
  drawParts(ctx, time);
  drawClips(ctx, time);
  drawCaptions(ctx, edits.captions, edits.captionStyle, time);
}
export {
  STEPS,
  meta2 as meta,
  params,
  renderFrame2 as renderFrame,
  setup
};
//# sourceMappingURL=data:application/json;base64,ewogICJ2ZXJzaW9uIjogMywKICAic291cmNlcyI6IFsic2NlbmVzL3BhbGV0dGVzLmpzb24iLCAic2NlbmVzL3BhbGV0dGVzMTYuanNvbiIsICJzY2VuZXMvdWkudHMiLCAic2NlbmVzL3dpbmRvdy50cyIsICJzY2VuZXMvbWFpbi50cyIsICIuLi8uLi8uLi8uLi8uLi8uLi90bXAvbWcvbW9ncmFmeS9ub2RlX21vZHVsZXMvbW9ncmFmeS9saWIvbm9kZV9tb2R1bGVzL0Btb2dyYWZ5L3J1bnRpbWUvZGlzdC9tYXRoLmpzIiwgIi4uLy4uLy4uLy4uLy4uLy4uL3RtcC9tZy9tb2dyYWZ5L25vZGVfbW9kdWxlcy9tb2dyYWZ5L2xpYi9ub2RlX21vZHVsZXMvQG1vZ3JhZnkvcnVudGltZS9kaXN0L21vdGlvbi5qcyIsICIuLi8uLi8uLi8uLi8uLi8uLi90bXAvbWcvbW9ncmFmeS9ub2RlX21vZHVsZXMvbW9ncmFmeS9saWIvbm9kZV9tb2R1bGVzL0Btb2dyYWZ5L3J1bnRpbWUvZGlzdC9jb2xvcnMuanMiLCAiLi4vLi4vLi4vLi4vLi4vLi4vdG1wL21nL21vZ3JhZnkvbm9kZV9tb2R1bGVzL21vZ3JhZnkvbGliL25vZGVfbW9kdWxlcy9AbW9ncmFmeS9ydW50aW1lL2Rpc3QvZmlsbS5qcyIsICIuLi8uLi8uLi8uLi8uLi8uLi90bXAvbWcvbW9ncmFmeS9ub2RlX21vZHVsZXMvbW9ncmFmeS9saWIvbm9kZV9tb2R1bGVzL0Btb2dyYWZ5L2NvcmUvZGlzdC90aW1lbGluZS1zY2hlbWEuanMiLCAiLi4vLi4vLi4vLi4vLi4vLi4vdG1wL21nL21vZ3JhZnkvbm9kZV9tb2R1bGVzL21vZ3JhZnkvbGliL25vZGVfbW9kdWxlcy9AbW9ncmFmeS9ydW50aW1lL2Rpc3QvdGltZWxpbmUuanMiLCAiLi4vLi4vLi4vLi4vLi4vLi4vdG1wL21nL21vZ3JhZnkvbm9kZV9tb2R1bGVzL21vZ3JhZnkvbGliL25vZGVfbW9kdWxlcy9AbW9ncmFmeS9ydW50aW1lL2Rpc3QvY2FwdGlvbnMuanMiLCAibW9ncmFmeS1lbnRyeTpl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QUFRLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxFQUFDLEdBQUcsY0FBZ0IsRUFBQyxJQUFNLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxTQUFXLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxhQUFlLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxTQUFXLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxJQUFNLENBQUMsSUFBTSxJQUFNLEVBQUksR0FBRyxPQUFTLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxRQUFVLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxRQUFVLENBQUMsS0FBTyxJQUFNLENBQUcsR0FBRyxXQUFhLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxTQUFXLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxhQUFlLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxNQUFRLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxXQUFhLENBQUMsS0FBTyxJQUFNLEdBQUssSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sSUFBTSxJQUFJLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxLQUFPLElBQU0sR0FBRyxHQUFHLFVBQVksQ0FBQyxHQUFLLEdBQUssR0FBSyxDQUFHLEdBQUcsZ0JBQWtCLENBQUMsR0FBSyxHQUFLLEdBQUssR0FBRyxHQUFHLGNBQWdCLENBQUMsS0FBTyxLQUFPLEdBQUssR0FBRyxrQkFBb0IsQ0FBQyxLQUFPLElBQU0sR0FBSyxHQUFHLEdBQUcsc0JBQXdCLENBQUMsS0FBTyxJQUFNLENBQUcsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssSUFBSSxFQUFFLEdBQUcsTUFBUSxDQUFDLEtBQUssSUFBSSxDQUFDLEdBQUcsVUFBWSxDQUFDLEtBQUssSUFBSSxHQUFHLEdBQUcsUUFBVSxDQUFDLElBQUksSUFBSSxHQUFHLEdBQUcsUUFBVSxDQUFDLEdBQUcsSUFBSSxHQUFHLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssSUFBSSxFQUFFLEdBQUcsVUFBWSxDQUFDLEdBQUcsSUFBSSxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssSUFBSSxDQUFDLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEVBQUMsRUFBQyxHQUFHLGdCQUFrQixFQUFDLElBQU0sQ0FBQyxHQUFLLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxHQUFLLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxHQUFLLElBQU0sRUFBSSxHQUFHLElBQU0sQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLE9BQVMsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxJQUFNLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxLQUFPLElBQU0sRUFBSSxHQUFHLFdBQWEsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFNBQVcsQ0FBQyxHQUFLLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsTUFBUSxDQUFDLEtBQU8sS0FBTyxLQUFPLElBQUksR0FBRyxXQUFhLENBQUMsS0FBTyxJQUFNLElBQU0sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sR0FBSyxJQUFJLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxJQUFNLElBQU0sR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxDQUFHLEdBQUcsZ0JBQWtCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGNBQWdCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGtCQUFvQixDQUFDLEtBQU8sSUFBTSxJQUFNLElBQUksR0FBRyxzQkFBd0IsQ0FBQyxLQUFPLElBQU0sRUFBSSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLENBQUMsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLENBQUMsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxFQUFDLEdBQUcsaUJBQW1CLEVBQUMsSUFBTSxDQUFDLEtBQU8sS0FBTyxHQUFLLEdBQUcsU0FBVyxDQUFDLEtBQU8sS0FBTyxHQUFLLEdBQUcsYUFBZSxDQUFDLEtBQU8sS0FBTyxHQUFLLEdBQUcsU0FBVyxDQUFDLEtBQU8sS0FBTyxHQUFLLEdBQUcsSUFBTSxDQUFDLElBQU0sS0FBTyxHQUFLLEdBQUcsT0FBUyxDQUFDLEtBQU8sS0FBTyxHQUFLLEdBQUcsUUFBVSxDQUFDLEtBQU8sS0FBTyxHQUFLLEdBQUcsUUFBVSxDQUFDLEtBQU8sSUFBTSxFQUFJLEdBQUcsV0FBYSxDQUFDLEtBQU8sS0FBTyxHQUFLLEdBQUcsU0FBVyxDQUFDLEtBQU8sS0FBTyxHQUFLLEdBQUcsYUFBZSxDQUFDLEdBQUssR0FBSyxHQUFLLEtBQUssR0FBRyxNQUFRLENBQUMsR0FBSyxHQUFLLEdBQUssR0FBRyxHQUFHLFdBQWEsQ0FBQyxLQUFPLElBQU0sSUFBTSxJQUFJLEdBQUcsVUFBWSxDQUFDLEtBQU8sS0FBTyxHQUFLLElBQUksR0FBRyxrQkFBb0IsQ0FBQyxLQUFPLElBQU0sSUFBTSxJQUFJLEdBQUcsVUFBWSxDQUFDLEdBQUssR0FBSyxHQUFLLENBQUcsR0FBRyxnQkFBa0IsQ0FBQyxHQUFLLEdBQUssR0FBSyxHQUFHLEdBQUcsY0FBZ0IsQ0FBQyxHQUFLLEdBQUssR0FBSyxJQUFJLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxJQUFNLElBQU0sR0FBRyxHQUFHLHNCQUF3QixDQUFDLEtBQU8sSUFBTSxFQUFJLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLEtBQUssQ0FBQyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssQ0FBQyxHQUFHLFVBQVksQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLElBQUksR0FBRyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLElBQUksRUFBRSxHQUFHLFVBQVksQ0FBQyxLQUFLLElBQUksR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssR0FBRyxFQUFDLEVBQUMsR0FBRyxjQUFnQixFQUFDLElBQU0sQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLElBQU0sQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLE9BQVMsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxLQUFPLEtBQU8sRUFBSSxHQUFHLFdBQWEsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsTUFBUSxDQUFDLEtBQU8sS0FBTyxLQUFPLElBQUksR0FBRyxXQUFhLENBQUMsS0FBTyxLQUFPLElBQU0sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sSUFBTSxJQUFJLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxLQUFPLElBQU0sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxDQUFHLEdBQUcsZ0JBQWtCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGNBQWdCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGtCQUFvQixDQUFDLEtBQU8sS0FBTyxJQUFNLElBQUksR0FBRyxzQkFBd0IsQ0FBQyxLQUFPLEtBQU8sRUFBSSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxFQUFDLEdBQUcsTUFBUSxFQUFDLElBQU0sQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLElBQU0sQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLE9BQVMsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxJQUFNLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFdBQWEsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsTUFBUSxDQUFDLEtBQU8sS0FBTyxLQUFPLElBQUksR0FBRyxXQUFhLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxDQUFHLEdBQUcsZ0JBQWtCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGNBQWdCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGtCQUFvQixDQUFDLEtBQU8sS0FBTyxLQUFPLElBQUksR0FBRyxzQkFBd0IsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxFQUFDLEdBQUcsU0FBVyxFQUFDLElBQU0sQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxJQUFNLElBQU0sR0FBSyxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLElBQU0sQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLE9BQVMsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxJQUFNLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFdBQWEsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsTUFBUSxDQUFDLEtBQU8sS0FBTyxLQUFPLElBQUksR0FBRyxXQUFhLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxDQUFHLEdBQUcsZ0JBQWtCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGNBQWdCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGtCQUFvQixDQUFDLEtBQU8sS0FBTyxLQUFPLElBQUksR0FBRyxzQkFBd0IsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxFQUFDLEdBQUcsYUFBZSxFQUFDLElBQU0sQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLElBQU0sQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLE9BQVMsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxJQUFNLElBQU0sR0FBSyxHQUFHLFFBQVUsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFdBQWEsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsTUFBUSxDQUFDLEtBQU8sS0FBTyxLQUFPLElBQUksR0FBRyxXQUFhLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxDQUFHLEdBQUcsZ0JBQWtCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGNBQWdCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGtCQUFvQixDQUFDLEtBQU8sS0FBTyxLQUFPLElBQUksR0FBRyxzQkFBd0IsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxFQUFDLEdBQUcsV0FBYSxFQUFDLElBQU0sQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFNBQVcsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLGFBQWUsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFNBQVcsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLElBQU0sQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLE9BQVMsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxHQUFLLEtBQU8sR0FBSyxHQUFHLFdBQWEsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFNBQVcsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLGFBQWUsQ0FBQyxHQUFLLEdBQUssR0FBSyxLQUFLLEdBQUcsTUFBUSxDQUFDLEdBQUssR0FBSyxHQUFLLEdBQUcsR0FBRyxXQUFhLENBQUMsR0FBSyxLQUFPLEtBQU8sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sSUFBTSxJQUFJLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxLQUFPLEdBQUssSUFBSSxHQUFHLFVBQVksQ0FBQyxHQUFLLEdBQUssR0FBSyxDQUFHLEdBQUcsZ0JBQWtCLENBQUMsR0FBSyxHQUFLLEdBQUssR0FBRyxHQUFHLGNBQWdCLENBQUMsR0FBSyxHQUFLLEdBQUssSUFBSSxHQUFHLGtCQUFvQixDQUFDLEdBQUssS0FBTyxLQUFPLEdBQUcsR0FBRyxzQkFBd0IsQ0FBQyxHQUFLLEtBQU8sR0FBSyxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsSUFBSSxHQUFHLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxRQUFVLENBQUMsSUFBSSxHQUFHLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxVQUFZLENBQUMsSUFBSSxHQUFHLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEVBQUUsRUFBQyxFQUFDLEdBQUcsVUFBWSxFQUFDLElBQU0sQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLElBQU0sQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLE9BQVMsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFFBQVUsQ0FBQyxJQUFNLEtBQU8sR0FBSyxHQUFHLFdBQWEsQ0FBQyxLQUFPLEtBQU8sR0FBSyxHQUFHLFNBQVcsQ0FBQyxJQUFNLElBQU0sRUFBSSxHQUFHLGFBQWUsQ0FBQyxLQUFPLEtBQU8sS0FBTyxJQUFJLEdBQUcsTUFBUSxDQUFDLEtBQU8sS0FBTyxLQUFPLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBTSxLQUFPLEtBQU8sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sSUFBTSxHQUFHLEdBQUcsa0JBQW9CLENBQUMsS0FBTyxLQUFPLElBQU0sSUFBSSxHQUFHLFVBQVksQ0FBQyxLQUFPLEtBQU8sS0FBTyxDQUFHLEdBQUcsZ0JBQWtCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGNBQWdCLENBQUMsS0FBTyxLQUFPLEtBQU8sSUFBSSxHQUFHLGtCQUFvQixDQUFDLElBQU0sS0FBTyxLQUFPLElBQUksR0FBRyxzQkFBd0IsQ0FBQyxJQUFNLEtBQU8sR0FBSyxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxFQUFDLEVBQUM7OztBQ0FodlksMkJBQUMsa0JBQWtCLEVBQUMsSUFBTSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLFdBQWEsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEsa0JBQWtCLE1BQVEsS0FBSSxHQUFHLHVCQUF1QixFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLHVCQUF1QixNQUFRLEtBQUksR0FBRyxZQUFZLEVBQUMsSUFBTSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLEdBQUcsSUFBSSxFQUFFLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsSUFBSSxJQUFJLElBQUksR0FBRyxHQUFHLFdBQWEsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEsWUFBWSxNQUFRLEtBQUksR0FBRyxjQUFjLEVBQUMsSUFBTSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsSUFBSSxJQUFJLElBQUksR0FBRyxHQUFHLFdBQWEsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEsY0FBYyxNQUFRLEtBQUksR0FBRyxxQkFBcUIsRUFBQyxJQUFNLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxJQUFNLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxPQUFTLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxJQUFJLElBQUksS0FBSyxHQUFHLEdBQUcsV0FBYSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssR0FBRyxFQUFDLEdBQUcsTUFBUSxxQkFBcUIsTUFBUSxLQUFJLEdBQUcsb0JBQW9CLEVBQUMsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsSUFBTSxDQUFDLElBQUksSUFBSSxHQUFHLEdBQUcsT0FBUyxDQUFDLElBQUksSUFBSSxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLFdBQWEsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEdBQUcsRUFBQyxHQUFHLE1BQVEsb0JBQW9CLE1BQVEsTUFBSyxHQUFHLHdCQUF3QixFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxJQUFJLElBQUksR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLElBQUksSUFBSSxLQUFLLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLHdCQUF3QixNQUFRLEtBQUksR0FBRyxvQkFBb0IsRUFBQyxJQUFNLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxJQUFNLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxPQUFTLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLElBQUksR0FBRyxHQUFHLE1BQVEsQ0FBQyxJQUFJLElBQUksSUFBSSxHQUFHLEdBQUcsV0FBYSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssR0FBRyxFQUFDLEdBQUcsTUFBUSxvQkFBb0IsTUFBUSxLQUFJLEdBQUcsd0JBQXdCLEVBQUMsSUFBTSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLFdBQWEsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEsd0JBQXdCLE1BQVEsS0FBSSxHQUFHLGdDQUFnQyxFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLElBQUksRUFBRSxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxLQUFLLElBQUksSUFBSSxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssSUFBSSxJQUFJLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLGlDQUFpQyxNQUFRLEtBQUksR0FBRyxpQ0FBaUMsRUFBQyxJQUFNLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxJQUFNLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxPQUFTLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsV0FBYSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLElBQUksR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssQ0FBQyxHQUFHLFVBQVksQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssRUFBRSxHQUFHLFFBQVUsQ0FBQyxLQUFLLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxJQUFJLEtBQUssRUFBRSxHQUFHLFVBQVksQ0FBQyxLQUFLLElBQUksRUFBRSxHQUFHLFVBQVksQ0FBQyxLQUFLLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxLQUFLLElBQUksRUFBRSxFQUFDLEdBQUcsTUFBUSxrQ0FBa0MsTUFBUSxNQUFLLEdBQUcsZ0JBQWdCLEVBQUMsSUFBTSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssSUFBSSxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLFdBQWEsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEsZ0JBQWdCLE1BQVEsS0FBSSxHQUFHLG1CQUFtQixFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksSUFBSSxHQUFHLEdBQUcsTUFBUSxDQUFDLElBQUksSUFBSSxJQUFJLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLG1CQUFtQixNQUFRLEtBQUksR0FBRyxzQkFBc0IsRUFBQyxJQUFNLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEdBQUcsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxJQUFNLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxPQUFTLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsV0FBYSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssR0FBRyxFQUFDLEdBQUcsTUFBUSxzQkFBc0IsTUFBUSxLQUFJLEdBQUcsU0FBVyxFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssRUFBRSxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssSUFBSSxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxJQUFJLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssSUFBSSxHQUFHLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLFdBQVcsTUFBUSxLQUFJLEdBQUcsYUFBZSxFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssSUFBSSxHQUFHLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLGVBQWUsTUFBUSxLQUFJLEdBQUcsbUJBQW1CLEVBQUMsSUFBTSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsSUFBSSxJQUFJLElBQUksR0FBRyxHQUFHLFdBQWEsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLENBQUMsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsR0FBRyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEsbUJBQW1CLE1BQVEsS0FBSSxHQUFHLG9CQUFvQixFQUFDLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLE9BQVMsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxHQUFHLElBQUksR0FBRyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxXQUFhLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssR0FBRyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssSUFBSSxDQUFDLEdBQUcsVUFBWSxDQUFDLEdBQUcsSUFBSSxHQUFHLEdBQUcsUUFBVSxDQUFDLEdBQUcsS0FBSyxDQUFDLEdBQUcsUUFBVSxDQUFDLEtBQUssSUFBSSxDQUFDLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEdBQUcsS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssSUFBSSxDQUFDLEdBQUcsVUFBWSxDQUFDLEtBQUssR0FBRyxDQUFDLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEVBQUMsR0FBRyxNQUFRLG9CQUFvQixNQUFRLE1BQUssR0FBRyxrQkFBa0IsRUFBQyxJQUFNLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxJQUFNLENBQUMsSUFBSSxJQUFJLEdBQUcsR0FBRyxPQUFTLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsV0FBYSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLEtBQUssRUFBRSxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssRUFBRSxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssRUFBRSxHQUFHLFVBQVksQ0FBQyxLQUFLLElBQUksR0FBRyxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksR0FBRyxFQUFDLEdBQUcsTUFBUSxxQkFBa0IsTUFBUSxNQUFLLEdBQUcsa0JBQWtCLEVBQUMsSUFBTSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLFdBQWEsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEscUJBQWtCLE1BQVEsS0FBSSxHQUFHLGFBQWEsRUFBQyxJQUFNLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxJQUFNLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxPQUFTLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsV0FBYSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssR0FBRyxFQUFDLEdBQUcsTUFBUSxnQkFBYSxNQUFRLEtBQUksR0FBRyxXQUFhLEVBQUMsSUFBTSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsSUFBSSxJQUFJLElBQUksR0FBRyxHQUFHLFdBQWEsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLENBQUMsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLENBQUMsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEsYUFBYSxNQUFRLEtBQUksR0FBRyxxQkFBcUIsRUFBQyxJQUFNLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxJQUFNLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxPQUFTLENBQUMsR0FBRyxHQUFHLENBQUMsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsV0FBYSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLEdBQUcsR0FBRyxHQUFHLE1BQVEsQ0FBQyxLQUFLLEtBQUssQ0FBQyxHQUFHLFVBQVksQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxHQUFHLEtBQUssRUFBRSxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssQ0FBQyxHQUFHLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssQ0FBQyxHQUFHLFVBQVksQ0FBQyxLQUFLLEdBQUcsR0FBRyxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxFQUFDLEdBQUcsTUFBUSxxQkFBcUIsTUFBUSxNQUFLLEdBQUcsdUJBQXVCLEVBQUMsSUFBTSxDQUFDLEdBQUcsR0FBRyxDQUFDLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsU0FBVyxDQUFDLEdBQUcsR0FBRyxDQUFDLEdBQUcsSUFBTSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsT0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxDQUFDLEdBQUcsS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLElBQUksSUFBSSxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsSUFBSSxJQUFJLElBQUksR0FBRyxHQUFHLFdBQWEsQ0FBQyxHQUFHLEdBQUcsQ0FBQyxHQUFHLFFBQVUsRUFBQyxTQUFXLENBQUMsS0FBSyxJQUFJLEdBQUcsR0FBRyxNQUFRLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsR0FBRyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsR0FBRyxLQUFLLEVBQUUsR0FBRyxRQUFVLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxTQUFXLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxVQUFZLENBQUMsS0FBSyxLQUFLLEVBQUUsR0FBRyxVQUFZLENBQUMsS0FBSyxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsS0FBSyxLQUFLLEdBQUcsRUFBQyxHQUFHLE1BQVEsZ0NBQWdDLE1BQVEsS0FBSSxHQUFHLG1CQUFtQixFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxJQUFJLElBQUksR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLElBQUksSUFBSSxLQUFLLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLElBQUksS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLG1CQUFtQixNQUFRLEtBQUksR0FBRyxxQkFBcUIsRUFBQyxJQUFNLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxJQUFNLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxPQUFTLENBQUMsS0FBSyxLQUFLLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxJQUFJLEdBQUcsR0FBRyxRQUFVLENBQUMsSUFBSSxLQUFLLEdBQUcsR0FBRyxTQUFXLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxhQUFlLENBQUMsSUFBSSxJQUFJLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxJQUFJLElBQUksS0FBSyxHQUFHLEdBQUcsV0FBYSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsUUFBVSxFQUFDLFNBQVcsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE1BQVEsQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFVBQVksQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssR0FBRyxFQUFDLEdBQUcsTUFBUSxxQkFBcUIsTUFBUSxLQUFJLEdBQUcsVUFBWSxFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLElBQUksR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksSUFBSSxHQUFHLEdBQUcsTUFBUSxDQUFDLElBQUksSUFBSSxJQUFJLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLFlBQVksTUFBUSxLQUFJLEdBQUcsVUFBWSxFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxLQUFLLEdBQUcsR0FBRyxXQUFhLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFVLEVBQUMsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFBUSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsUUFBVSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsU0FBVyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssS0FBSyxFQUFFLEdBQUcsVUFBWSxDQUFDLEtBQUssSUFBSSxFQUFFLEdBQUcsYUFBZSxDQUFDLEtBQUssS0FBSyxHQUFHLEVBQUMsR0FBRyxNQUFRLFlBQVksTUFBUSxLQUFJLEdBQUcsU0FBVyxFQUFDLElBQU0sQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLElBQU0sQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLE9BQVMsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFFBQVUsQ0FBQyxLQUFLLEtBQUssR0FBRyxHQUFHLFNBQVcsQ0FBQyxJQUFJLElBQUksRUFBRSxHQUFHLGFBQWUsQ0FBQyxLQUFLLEtBQUssS0FBSyxHQUFHLEdBQUcsTUFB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QUM7QUFBRyxRQUFFLE9BQU8sR0FBRyxDQUFDO0FBQUcsUUFBRSxPQUFPLElBQUksR0FBRyxDQUFDO0FBQUcsVUFBSSxNQUFNO0FBQUUsVUFBRSxPQUFPLEdBQUcsQ0FBQztBQUFHLFVBQUUsT0FBTyxHQUFHLENBQUM7QUFBRyxVQUFFLFVBQVU7QUFBQSxNQUFHLE9BQU87QUFBRSxVQUFFLE9BQU8sSUFBSSxHQUFHLENBQUM7QUFBRyxVQUFFLE9BQU8sR0FBRyxDQUFDO0FBQUcsVUFBRSxPQUFPLEdBQUcsQ0FBQztBQUFHLFVBQUUsT0FBTyxJQUFJLEdBQUcsQ0FBQztBQUFBLE1BQUc7QUFBQSxJQUFFLFdBQ2xRLEVBQUUsTUFBTSxLQUFLO0FBQUUsWUFBTSxJQUFJLEtBQUssSUFBSSxHQUFHLElBQUcsR0FBRyxLQUFLLElBQUksSUFBSSxLQUFLLElBQUksR0FBRyxLQUFLLElBQUksRUFBRSxHQUFHLEtBQUssSUFBSSxJQUFJLEtBQUssSUFBSSxHQUFHLElBQUksS0FBSyxJQUFJLEdBQUcsSUFBSSxDQUFDLEdBQUcsTUFBTSxJQUFJLEVBQUU7QUFBRyxRQUFFLE9BQU8sSUFBSSxJQUFJLElBQUksRUFBRTtBQUFHLFFBQUUsT0FBTyxHQUFHLENBQUM7QUFBRyxRQUFFLE9BQU8sSUFBSSxJQUFJLElBQUksRUFBRTtBQUFHLFVBQUksTUFBTTtBQUFFLFVBQUUsT0FBTyxHQUFHLENBQUM7QUFBRyxVQUFFLFVBQVU7QUFBQSxNQUFHLE9BQU87QUFBRSxVQUFFLE9BQU8sSUFBSSxJQUFJLElBQUksRUFBRTtBQUFHLFVBQUUsT0FBTyxHQUFHLENBQUM7QUFBRyxVQUFFLE9BQU8sSUFBSSxJQUFJLElBQUksRUFBRTtBQUFBLE1BQUc7QUFBQSxJQUFFLE9BQ3BWO0FBQUUsWUFBTSxJQUFJLE9BQU8sSUFBSSxJQUFJLFFBQVEsSUFBSSxRQUFRLE1BQUssSUFBSSxRQUFRLEtBQUssSUFBSSxHQUFHLElBQUksT0FBTyxHQUFHLEtBQUs7QUFBRyxVQUFJLE1BQU07QUFBRSxVQUFFLE9BQU8sR0FBRyxJQUFJLENBQUM7QUFBRyxVQUFFLGNBQWMsR0FBRyxJQUFJLElBQUksR0FBRyxHQUFHLElBQUksSUFBSSxHQUFHLEdBQUcsSUFBSSxDQUFDO0FBQUcsVUFBRSxPQUFPLEdBQUcsSUFBSSxDQUFDO0FBQUcsVUFBRSxjQUFjLEdBQUcsSUFBSSxJQUFJLEdBQUcsR0FBRyxJQUFJLElBQUksR0FBRyxHQUFHLElBQUksQ0FBQztBQUFHLFVBQUUsVUFBVTtBQUFBLE1BQUcsT0FBTztBQUFFLGNBQU0sSUFBSSxLQUFLLElBQUksR0FBRyxJQUFJLElBQUksQ0FBQztBQUFHLFVBQUUsT0FBTyxJQUFJLEdBQUcsQ0FBQztBQUFHLFVBQUUsaUJBQWlCLEdBQUcsR0FBRyxHQUFHLElBQUksQ0FBQztBQUFHLFVBQUUsT0FBTyxHQUFHLElBQUksQ0FBQztBQUFHLFVBQUUsaUJBQWlCLEdBQUcsR0FBRyxJQUFJLEdBQUcsQ0FBQztBQUFHLFVBQUUsT0FBTyxJQUFJLEdBQUcsQ0FBQztBQUFHLFVBQUUsaUJBQWlCLEdBQUcsR0FBRyxHQUFHLElBQUksQ0FBQztBQUFHLFVBQUUsT0FBTyxHQUFHLElBQUksQ0FBQztBQUFHLFVBQUUsaUJBQWlCLEdBQUcsR0FBRyxJQUFJLEdBQUcsQ0FBQztBQUFBLE1BQUc7QUFBQSxJQUFFO0FBQUEsRUFDdmlCO0FBQ0EsTUFBSSxLQUFLLEdBQUc7QUFBRSxTQUFLLElBQUk7QUFBRyxNQUFFLFlBQVksSUFBSSxFQUFFLFNBQVMsRUFBRTtBQUFHLE1BQUUsS0FBSztBQUFBLEVBQUc7QUFDdEUsTUFBSSxLQUFLLEdBQUc7QUFBRSxTQUFLLFFBQVEsQ0FBQztBQUFHLE1BQUUsY0FBYyxJQUFJQSxPQUFNLEVBQUU7QUFBRyxNQUFFLFlBQVk7QUFBSyxNQUFFLFVBQVU7QUFBUyxNQUFFLE9BQU87QUFBRyxNQUFFLFVBQVU7QUFBQSxFQUFRO0FBQ3RJLE1BQUksRUFBRSxNQUFNLE9BQU8sUUFBUSxHQUFHO0FBQUUsVUFBTSxJQUFJLElBQUksSUFBSTtBQUFNLE1BQUUsVUFBVTtBQUFHLE1BQUUsT0FBTyxJQUFJLElBQUksR0FBRyxJQUFJLElBQUksSUFBSSxDQUFDO0FBQUcsTUFBRSxjQUFjLElBQUksSUFBSSxHQUFHLElBQUksSUFBSSxJQUFJLElBQUksS0FBSyxJQUFJLElBQUksR0FBRyxJQUFJLElBQUksSUFBSSxJQUFJLEtBQUssSUFBSSxJQUFJLEdBQUcsSUFBSSxJQUFJLElBQUksQ0FBQztBQUFHLE1BQUUsY0FBYyxJQUFJQSxPQUFNLEVBQUU7QUFBRyxNQUFFLFlBQVk7QUFBSyxNQUFFLE9BQU87QUFBQSxFQUFHO0FBQ3RSO0FBQ08sU0FBUyxLQUFLLEdBQUcsR0FBRyxHQUFHLEdBQUcsS0FBSyxHQUFHLE1BQU0sRUFBRSxPQUFPLEtBQUssR0FBRztBQUM5RCxNQUFJLEtBQUssRUFBRztBQUFRLFFBQU0sS0FBSyxFQUFFLElBQUksRUFBRSxJQUFJLElBQUk7QUFDL0MsSUFBRSxjQUFjLElBQUksS0FBSyxLQUFLLEdBQUU7QUFBRyxJQUFFLFlBQVksSUFBSSxLQUFLLEVBQUU7QUFBRyxJQUFFLFlBQVk7QUFDN0UsTUFBSSxNQUFNLENBQUMsSUFBSSxFQUFFLENBQUM7QUFDbEIsTUFBSSxFQUFFLE1BQU0sS0FBSztBQUFFLFVBQU0sS0FBSyxFQUFFLElBQUksRUFBRSxJQUFJLEtBQUssR0FBRyxLQUFLLEVBQUUsSUFBSSxJQUFJLEtBQUssRUFBRSxJQUFJLEtBQUssTUFBTSxLQUFLLEtBQUssSUFBSSxJQUFJO0FBQUcsVUFBTUMsS0FBSSxPQUFLO0FBQUUsWUFBTSxJQUFJLElBQUk7QUFBRyxhQUFPLENBQUMsSUFBSSxJQUFJLEtBQUssSUFBSSxJQUFJLElBQUksS0FBSyxJQUFJLEtBQUssS0FBSyxJQUFJLElBQUksSUFBSSxLQUFLLElBQUksSUFBSSxJQUFJLEVBQUUsSUFBSSxJQUFJLElBQUksRUFBRSxDQUFDO0FBQUEsSUFBRztBQUFHLE1BQUUsVUFBVTtBQUFHLE1BQUUsT0FBTyxJQUFJLEVBQUU7QUFBRyxhQUFTLElBQUksR0FBRyxLQUFLLElBQUksSUFBSyxHQUFFLE9BQU8sR0FBR0EsR0FBRSxJQUFJLEtBQUssQ0FBQyxDQUFDO0FBQUcsTUFBRSxPQUFPO0FBQUcsVUFBTUEsR0FBRSxDQUFDO0FBQUcsUUFBSSxDQUFDLEtBQUssSUFBSTtBQUFBLEVBQUcsT0FDclg7QUFBRSxVQUFNLEtBQUssRUFBRSxJQUFJLEVBQUUsSUFBSTtBQUFHLFVBQU0sQ0FBQyxLQUFLLElBQUksSUFBSSxDQUFDLEdBQUcsRUFBRSxLQUFLLEVBQUUsSUFBSSxFQUFFLEtBQUssQ0FBQztBQUFHLE1BQUUsVUFBVTtBQUFHLE1BQUUsT0FBTyxJQUFJLEVBQUUsQ0FBQztBQUFHLE1BQUUsT0FBTyxJQUFJLENBQUMsSUFBSSxHQUFHLElBQUksQ0FBQyxDQUFDO0FBQUcsTUFBRSxPQUFPO0FBQUEsRUFBRztBQUM3SixJQUFFLFVBQVU7QUFBRyxJQUFFLE9BQU8sSUFBSSxDQUFDLEdBQUcsSUFBSSxDQUFDLENBQUM7QUFBRyxJQUFFLE9BQU8sSUFBSSxDQUFDLElBQUksS0FBSyxJQUFJLENBQUMsSUFBSSxHQUFHO0FBQUcsSUFBRSxPQUFPLElBQUksQ0FBQyxJQUFJLEtBQUssSUFBSSxDQUFDLElBQUksR0FBRztBQUFHLElBQUUsS0FBSztBQUM1SCxNQUFJLE9BQU8sS0FBSyxLQUFJO0FBQUUsVUFBTSxLQUFLLFFBQVEsUUFBUSxRQUFRLE9BQU8sS0FBSyxFQUFFO0FBQUcsTUFBRSxZQUFZLElBQUksRUFBRSxTQUFTLEVBQUU7QUFBRyxNQUFFLFNBQVMsS0FBSyxLQUFLLEtBQUssR0FBRyxJQUFJLEVBQUU7QUFBRyxNQUFFLEdBQUcsS0FBSyxJQUFJLElBQUksRUFBRSxHQUFHLFFBQVEsTUFBTSxNQUFNLEtBQUssRUFBRSxJQUFJLElBQUksVUFBVSxHQUFHLEdBQUcsQ0FBQztBQUFBLEVBQUc7QUFDbE87QUFDTyxTQUFTLFFBQVEsR0FBRyxHQUFHLEdBQUcsR0FBRyxJQUFJLElBQUk7QUFDMUMsUUFBTSxJQUFJLElBQUk7QUFBSSxJQUFFLEtBQUs7QUFBRyxJQUFFLFVBQVUsR0FBRyxDQUFDO0FBQUcsSUFBRSxNQUFNLEdBQUcsQ0FBQztBQUMzRCxLQUFHLEdBQUcsR0FBRyxHQUFHLElBQUksSUFBSSxJQUFJLEtBQUssSUFBSSxHQUFHLEdBQUUsR0FBRyxJQUFJLEVBQUUsT0FBTyxHQUFHLElBQUksRUFBRSxXQUFXLENBQUM7QUFDM0UsUUFBTSxPQUFPLElBQUksRUFBRSxTQUFTLEtBQUssQ0FBQyxJQUFJLENBQUMsS0FBSyxLQUFLLEdBQUcsSUFBSSxDQUFDLEdBQUcsR0FBRyxDQUFDLEdBQUcsSUFBRztBQUN0RSxhQUFXLENBQUMsR0FBRyxHQUFHLENBQUMsS0FBSyxHQUFJLE1BQUssR0FBRyxHQUFHLEdBQUcsQ0FBQyxHQUFHLEdBQUcsQ0FBQyxHQUFHLEdBQUcsQ0FBQztBQUN6RCxhQUFXLEtBQUssT0FBTyxPQUFPLEVBQUUsR0FBRztBQUFFLFVBQU0sR0FBRyxHQUFHLEdBQUcsRUFBRSxHQUFHLEVBQUUsR0FBRyxFQUFFLEdBQUcsRUFBRSxHQUFHLEdBQUcsTUFBTSxHQUFHLENBQUM7QUFBRyxNQUFFLEdBQUcsRUFBRSxHQUFHLEVBQUUsR0FBRyxFQUFFLEtBQUssRUFBRSxNQUFNLElBQUksRUFBRSxHQUFHLFFBQVEsTUFBTSxNQUFNLEtBQUssRUFBRSxJQUFJLElBQUksU0FBUyxDQUFDO0FBQUEsRUFBRztBQUMvSyxJQUFFLFFBQVE7QUFBRyxTQUFPLEtBQUs7QUFDM0I7QUFHTyxTQUFTLFFBQVEsR0FBRyxHQUFHLElBQUksSUFBSSxJQUFJLE1BQU0sRUFBRSxJQUFJLEdBQUcsT0FBTyxJQUFJLEtBQUssS0FBSyxJQUFJLENBQUMsR0FBRztBQUNwRixRQUFNLElBQUksQ0FBQyxHQUFHLE1BQU0sRUFBRSxHQUFHLEdBQUcsUUFBUSxDQUFDLEdBQUcsS0FBSyxDQUFDLEdBQUcsR0FBRyxHQUFHLE1BQU07QUFBRSxNQUFFLE9BQU8sR0FBRyxDQUFDO0FBQVMsTUFBRSxZQUFZO0FBQVEsTUFBRSxZQUFZLElBQUksRUFBRSxJQUFJLENBQUM7QUFBRyxNQUFFLFNBQVMsR0FBRyxHQUFHLENBQUM7QUFBRyxXQUFPLEVBQUUsR0FBRyxDQUFDO0FBQUEsRUFBRztBQUM1SyxRQUFNLEtBQUssSUFBSSxLQUFJLEtBQUssSUFBSTtBQUFLLE1BQUksVUFBVSxNQUFNLElBQUksR0FBRyxPQUFPLEtBQUs7QUFBSSxRQUFNLFFBQVEsQ0FBQztBQUMzRixRQUFNLE9BQU8sQ0FBQ0MsTUFBSyxRQUFRO0FBQUUsVUFBTSxLQUFLLEtBQUssSUFBSUEsS0FBSSxHQUFHLEdBQUcsSUFBSSxHQUFHLEVBQUUsS0FBSyxDQUFDLENBQUM7QUFBRyxVQUFNLElBQUk7QUFBRyxRQUFJLENBQUMsU0FBUztBQUFFLFlBQU0sS0FBS0EsS0FBSSxHQUFHLEdBQUcsSUFBSTtBQUFHLE1BQUFBLEtBQUksS0FBSyxLQUFLLE1BQU0sR0FBRyxPQUFPLElBQUksTUFBSyxLQUFLO0FBQUcsU0FBRyxLQUFLLEtBQUssS0FBSyxFQUFFLEtBQUssQ0FBQyxLQUFLLEdBQUcsT0FBTyxJQUFJLE1BQUssQ0FBQztBQUFHLFFBQUUsWUFBWSxJQUFJLEVBQUUsSUFBSSxDQUFDO0FBQUcsUUFBRSxTQUFTLEdBQUcsT0FBTyxLQUFLLE1BQUssSUFBSSxHQUFFO0FBQUEsSUFBRztBQUFFLFNBQUs7QUFBQSxFQUFJO0FBQzNULFFBQU1DLE9BQU0sSUFBSSxNQUFNLENBQUMsR0FBRyxHQUFHLE1BQU07QUFBRSxRQUFJLElBQUk7QUFBRyxlQUFXLENBQUMsR0FBRyxHQUFHLEtBQUssR0FBRztBQUFFLFVBQUksQ0FBQyxFQUFHLElBQUcsR0FBRyxJQUFJLEdBQUcsS0FBSyxNQUFNLElBQUksT0FBTSxJQUFJLE1BQU0sS0FBSyxDQUFDO0FBQUcsV0FBSyxFQUFFLEdBQUcsTUFBTSxLQUFLLENBQUM7QUFBQSxJQUFHO0FBQUUsV0FBTztBQUFBLEVBQUc7QUFDOUssUUFBTSxNQUFNLE1BQU07QUFDaEIsVUFBTSxNQUFNLENBQUMsR0FBRyxJQUFJLEdBQUcsS0FBSyxNQUFNO0FBQUUsVUFBSSxDQUFDLFFBQVMsSUFBRyxHQUFHLEdBQUcsT0FBTyxJQUFJLENBQUM7QUFBRyxXQUFLLEVBQUUsR0FBRyxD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QUFJLEtBQUssSUFBSTtBQUFHLE9BQUssR0FBRyxHQUFHLE1BQU0sSUFBSSxNQUFNLElBQUksRUFBRSxLQUFLO0FBQUcsT0FBSyxHQUFHLEdBQUcsT0FBTyxLQUFLLE1BQU0sTUFBTSxJQUFJLEVBQUUsTUFBTTtBQUN4SCxRQUFNLE1BQU0sS0FBSyxLQUFLLEVBQUUsVUFBVTtBQUNsQyxNQUFJLEtBQUssSUFBSSxHQUFFLEdBQUcsRUFBRSxPQUFPLEtBQUssTUFBTSxFQUFFLE1BQU0sTUFBTSxLQUFLLEVBQUUsT0FBTyxJQUFJLFVBQVUsR0FBRyxJQUFJLElBQUksR0FBRyxDQUFDO0FBQy9GLE1BQUksS0FBSyxLQUFJO0FBQUUsVUFBTSxJQUFJLElBQUksS0FBSztBQUFHLE1BQUUsR0FBRyxZQUFZLEtBQUssTUFBTSxFQUFFLE1BQU0sTUFBTSxLQUFLLEVBQUUsSUFBSSxFQUFFLENBQUM7QUFBRyxTQUFLLEdBQUcsR0FBRyxPQUFPLEtBQUssTUFBTSxJQUFJLEVBQUUsT0FBTyxDQUFDO0FBQUcsTUFBRSxHQUFHLEVBQUUsT0FBTyxLQUFLLE1BQU0sRUFBRSxNQUFNLE1BQU0sS0FBSyxFQUFFLE9BQU8sRUFBRSxDQUFDO0FBQUEsRUFBRztBQUN6TSxLQUFHLEdBQUcsTUFBTSxHQUFHLEtBQUssSUFBSSxHQUFHLElBQUksS0FBSyxHQUFHLEtBQUksQ0FBQyxDQUFDO0FBQUcsS0FBRyxHQUFHLE9BQU8sTUFBTSxFQUFFLFFBQVEsSUFBSSxHQUFHLElBQUksSUFBSSxHQUFHLElBQUksS0FBSyxHQUFHLElBQUcsQ0FBQyxDQUFDO0FBQ2hILEdBQUMsR0FBRyxNQUFNLEdBQUcsS0FBSyxHQUFHLElBQUksRUFBRSxRQUFRLENBQUMsR0FBRyxNQUFNLEtBQUssR0FBRyxHQUFHLE9BQU8sS0FBSyxHQUFHLE1BQU0sSUFBSSxJQUFJLEVBQUUsT0FBTyxFQUFFLElBQUksTUFBTSxJQUFJLEtBQUssS0FBSyxFQUFFLFFBQVEsS0FBSyxDQUFDLENBQUMsQ0FBQyxDQUFDLENBQUM7QUFDNUksR0FBQyxDQUFDLEdBQUcsTUFBTSxJQUFJLEdBQUcsQ0FBQyxHQUFHLFFBQVEsSUFBSSxHQUFHLENBQUMsVUFBVSxJQUFJLEdBQUcsQ0FBQyxHQUFHLE1BQU0sSUFBSSxDQUFDLEVBQUUsUUFBUSxDQUFDLENBQUMsR0FBRyxDQUFDLE1BQU0sS0FBSyxHQUFHLEdBQUcsR0FBRyxNQUFNLElBQUksTUFBTSxHQUFHLE9BQU8sRUFBRSxTQUFTLEVBQUUsS0FBSyxDQUFDO0FBQ3ZKLElBQUUsUUFBUTtBQUNWLE1BQUksUUFBUSxFQUFHO0FBRWYsSUFBRSxLQUFLO0FBQUcsSUFBRSxVQUFVLE9BQU8sTUFBTSxDQUFDO0FBQUcsSUFBRSxVQUFVO0FBQUcsSUFBRSxLQUFLLEdBQUcsR0FBRyxNQUFNLEVBQUU7QUFBRyxJQUFFLEtBQUs7QUFDckYsSUFBRSxHQUFHLFlBQVksSUFBSSxJQUFJLEVBQUUsR0FBRyxRQUFRLE1BQU0sTUFBTSxLQUFLLEVBQUUsR0FBRyxDQUFDO0FBQUcsS0FBRyxHQUFHLEtBQUssS0FBSyxLQUFLLElBQUksR0FBRyxJQUFJLEtBQUssR0FBRyxLQUFJLENBQUMsQ0FBQztBQUFHLEtBQUcsR0FBRyxLQUFLLEdBQUcsSUFBSSxJQUFJLEdBQUcsSUFBSSxLQUFLLEdBQUcsSUFBRyxDQUFDLENBQUM7QUFDM0osSUFBRSxHQUFHLFNBQVMsT0FBTyxJQUFJLEVBQUUsR0FBRyxPQUFPLE1BQU0sTUFBTSxLQUFLLEVBQUUsSUFBSSxJQUFJLFNBQVMsQ0FBQztBQUFHLElBQUUsR0FBRyxXQUFXLEtBQUssSUFBSSxFQUFFLE1BQU0sTUFBTSxLQUFLLEVBQUUsT0FBTyxJQUFJLFNBQVMsQ0FBQztBQUFHLE9BQUssR0FBRyxHQUFHLE9BQU8sS0FBSyxJQUFJLElBQUksRUFBRSxLQUFLO0FBQ3pMLE1BQUksSUFBSTtBQUFNLGFBQVcsT0FBTyxFQUFFLE1BQU07QUFBRSxRQUFJLElBQUksS0FBSyxFQUFHO0FBQVUsVUFBTSxLQUFLLElBQUksTUFBTSxJQUFJLElBQUk7QUFDL0YsUUFBSSxJQUFJLEtBQUssRUFBRyxJQUFHLEdBQUcsR0FBRyxLQUFLLElBQUksS0FBSyxJQUFJLEdBQUcsSUFBSSxPQUFPLENBQUMsR0FBRyxJQUFJLEtBQUssSUFBSSxDQUFDLENBQUM7QUFBRyxTQUFLLEdBQUcsR0FBRyxNQUFNLElBQUksSUFBSSxNQUFNLEVBQUUsT0FBTyxJQUFJLENBQUM7QUFBRyxNQUFFLEdBQUcsSUFBSSxHQUFHLElBQUksSUFBSSxFQUFFLE1BQU0sSUFBSSxLQUFLLElBQUksRUFBRSxPQUFPLEVBQUUsSUFBSSxJQUFJLEVBQUUsR0FBRyxHQUFHLElBQUksRUFBRSxDQUFDO0FBQUcsU0FBSyxHQUFHLEdBQUcsR0FBRyxLQUFLLEtBQUssS0FBSSxJQUFJLEVBQUUsT0FBTyxJQUFJLENBQUM7QUFBRyxTQUFLLEtBQUssSUFBSTtBQUFBLEVBQUc7QUFDalIsSUFBRSxZQUFZLElBQUksRUFBRSxJQUFJO0FBQUcsSUFBRSxTQUFTLElBQUksSUFBSSxLQUFLLEtBQUssQ0FBQztBQUFHLE9BQUs7QUFDakUsUUFBTSxPQUFPLEtBQUssRUFBRSxVQUFVLENBQUMsR0FBRyxNQUFNO0FBQ3hDLE1BQUksRUFBRSxPQUFPLEVBQUUsSUFBSSxDQUFDLElBQUksRUFBRyxJQUFHLEdBQUcsR0FBRyxNQUFNLEVBQUUsSUFBSSxDQUFDLElBQUksSUFBSSxLQUFLLElBQUksR0FBRyxJQUFJLE9BQU8sQ0FBQyxHQUFHLEVBQUUsSUFBSSxDQUFDLENBQUMsQ0FBQztBQUM3RixhQUFXLEtBQUssTUFBTTtBQUFFLFVBQU0sS0FBSyxNQUFNLEVBQUU7QUFBRyxRQUFJLEVBQUUsS0FBSyxFQUFHO0FBQVUsVUFBTSxJQUFJLEtBQUssS0FBSyxFQUFFO0FBQzFGLFFBQUksRUFBRSxLQUFLO0FBQUUsUUFBRSxLQUFLO0FBQUcsUUFBRSxVQUFVLElBQUksRUFBRTtBQUFHLFFBQUUsT0FBTyxFQUFFLE9BQU8sS0FBSyxLQUFLLENBQUM7QUFBRyxXQUFLLEdBQUcsR0FBRyxPQUFPLEdBQUcsR0FBRyxNQUFNLEVBQUUsT0FBTyxFQUFFLENBQUM7QUFBRyxRQUFFLFFBQVE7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R0FBRyxDQUFDO0FBQUcsTUFBRSxLQUFLO0FBQUcsVUFBTSxJQUFJLEVBQUUsR0FBRyxHQUFHLEtBQUssR0FBRyxFQUFFLEdBQUcsUUFBUSxNQUFNLElBQUksS0FBSyxFQUFFLEdBQUcsQ0FBQztBQUFHLE1BQUUsR0FBRyxHQUFHLE1BQU0sSUFBSSxHQUFHLEdBQUcsRUFBRSxNQUFNLElBQUksS0FBSyxFQUFFLEdBQUcsQ0FBQztBQUFBLEVBQUcsQ0FBQztBQUM3UCxJQUFFLEdBQUcsYUFBYSxLQUFLLEtBQUssRUFBRSxHQUFHLFFBQVEsTUFBTSxJQUFJLEtBQUssRUFBRSxHQUFHLENBQUM7QUFDOUQsT0FBSyxRQUFRLENBQUMsQ0FBQyxHQUFHLEVBQUUsR0FBRyxNQUFNO0FBQUUsVUFBTSxJQUFJLE1BQU0sSUFBSTtBQUFJLFFBQUksR0FBRyxHQUFHLEtBQUssSUFBSSxHQUFHLEVBQUU7QUFBRyxRQUFJLEtBQUssT0FBTyxHQUFHO0FBQUUsVUFBSSxDQUFDLEtBQUssTUFBTSxFQUFHLElBQUcsR0FBRyxLQUFLLElBQUksSUFBSSxJQUFJLElBQUksR0FBRyxJQUFJLEVBQUUsb0JBQW9CLEVBQUUsUUFBUSxHQUFHLENBQUM7QUFBRyxRQUFFLEdBQUcsR0FBRyxLQUFLLEdBQUcsRUFBRSxNQUFNLElBQUksS0FBSyxFQUFFLElBQUksR0FBRyxJQUFJLElBQUksS0FBSyxDQUFDO0FBQUEsSUFBRztBQUFBLEVBQUUsQ0FBQztBQUNuUTtBQUNBLFNBQVMsSUFBSSxHQUFHLEdBQUcsR0FBRyxHQUFHLElBQUk7QUFBRSxLQUFHLEdBQUcsSUFBSSxLQUFJLEdBQUcsTUFBTSxNQUFNLEtBQUssS0FBSyxJQUFJLEVBQUUsTUFBTSxJQUFJLE1BQU0sSUFBSSxLQUFLLEVBQUUsU0FBUyxFQUFFLEtBQUssR0FBRyxHQUFHO0FBQUcsTUFBSSxJQUFJO0FBQUUsTUFBRSxjQUFjLElBQUksRUFBRSxTQUFTO0FBQUcsTUFBRSxZQUFZO0FBQUssTUFBRSxVQUFVLEVBQUUsV0FBVztBQUFTLE1BQUUsVUFBVTtBQUFHLE1BQUUsT0FBTyxJQUFJLEdBQUcsSUFBSSxDQUFDO0FBQUcsTUFBRSxPQUFPLElBQUksS0FBSyxJQUFJLEdBQUc7QUFBRyxNQUFFLE9BQU8sSUFBSSxNQUFNLElBQUksR0FBRztBQUFHLE1BQUUsT0FBTztBQUFHLE1BQUUsVUFBVTtBQUFRLE1BQUUsV0FBVztBQUFBLEVBQVM7QUFBRTtBQUd6WCxTQUFTLElBQUksR0FBRyxHQUFHLElBQUksR0FBRyxHQUFHLE9BQU87QUFDbEMsUUFBTSxJQUFJLE9BQUssTUFBTSxTQUFTLE1BQU0sUUFBUSxJQUFJLE1BQUssTUFBTSxRQUFRLElBQUksT0FBTyxHQUFHLEtBQUssQ0FBQyxDQUFDLEdBQUcsQ0FBQyxNQUFNLE9BQU8sTUFBTSxXQUFXLElBQUksSUFBSSxFQUFFLEdBQUcsR0FBRyxRQUFRLEVBQUUsQ0FBQyxDQUFDO0FBQUcsTUFBSSxJQUFJLEtBQUssTUFBTSxPQUFPLENBQUMsR0FBRyxNQUFNLElBQUksR0FBRyxDQUFDLEdBQUcsQ0FBQyxJQUFJO0FBQUcsUUFBTSxPQUFPLElBQUksSUFBSTtBQUNyTyxRQUFNLE1BQU0sQ0FBQyxHQUFHLEdBQUcsSUFBSSxPQUFPO0FBQUUsTUFBRSxPQUFPLEdBQUcsRUFBRTtBQUFTLE1BQUUsWUFBWTtBQUFRLE1BQUUsWUFBWSxJQUFJLEVBQUUsRUFBRTtBQUFHLE1BQUUsU0FBUyxHQUFHLEdBQUcsRUFBRTtBQUFBLEVBQUc7QUFDNUgsYUFBVyxLQUFLLE9BQU87QUFBRSxVQUFNLENBQUMsR0FBRyxHQUFHLElBQUksRUFBRSxJQUFJLEdBQUcsSUFBSSxHQUFHLENBQUM7QUFBRyxRQUFJLE9BQU8sTUFBTSxVQUFVO0FBQUUsVUFBSSxHQUFHLEdBQUcsUUFBUSxNQUFNLFFBQVEsQ0FBQyxJQUFJLE9BQU0sTUFBTSxRQUFRLElBQUksT0FBTSxNQUFNLFFBQVEsSUFBSSxPQUFNLElBQUksRUFBRSxDQUFDLENBQUM7QUFBRyxVQUFJLElBQUk7QUFBRSxZQUFJLElBQUksS0FBSyxJQUFJLEVBQUUsR0FBRyxJQUFJLFFBQVEsSUFBSSxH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LEdBQUcsTUFBTSxJQUFJLElBQUksRUFBRSxPQUFPLE1BQU0sS0FBSyxDQUFDO0FBQUcsT0FBSyxHQUFHLEdBQUcsUUFBUSxNQUFNLElBQUksSUFBSSxFQUFFLEtBQUs7QUFBRyxPQUFLLEdBQUcsR0FBRyxHQUFHLE1BQU0sSUFBSSxJQUFJLEVBQUUsS0FBSztBQUFHLElBQUUsWUFBWSxJQUFJLEVBQUUsSUFBSTtBQUFHLElBQUUsU0FBUyxNQUFNLElBQUksS0FBSyxNQUFNLENBQUM7QUFDbFIsUUFBTSxLQUFLLEtBQUssTUFBTSxHQUFHLEdBQUcsSUFBSSxNQUFNLElBQUksSUFBSSxPQUFPLEVBQUUsR0FBRyxJQUFJLE9BQU8sS0FBSyxJQUFJLEdBQUcsS0FBSyxDQUFDLENBQUM7QUFBRyxNQUFJLE9BQU8sRUFBRyxJQUFHLEdBQUcsS0FBSyxLQUFLLEVBQUUsQ0FBQyxHQUFHLEVBQUUsQ0FBQyxHQUFHLENBQUMsR0FBRyxLQUFLLEtBQUssRUFBRSxDQUFDLEdBQUcsRUFBRSxDQUFDLEdBQUcsQ0FBQyxHQUFHLEdBQUcsSUFBSSxLQUFLLEdBQUcsR0FBRSxHQUFHLElBQUksQ0FBQztBQUM1TCxNQUFJLFFBQVEsQ0FBQyxDQUFDRCxPQUFNLEtBQUssR0FBRyxHQUFHLE9BQU8sS0FBSyxHQUFHLE1BQU07QUFBRSxVQUFNLElBQUksS0FBSyxDQUFDO0FBQUcsUUFBSSxLQUFLLEVBQUc7QUFBUSxNQUFFLEtBQUs7QUFBRyxNQUFFLGVBQWUsTUFBTSxJQUFJLEdBQUc7QUFBRyxNQUFFLFVBQVUsSUFBSSxJQUFJLEtBQUssRUFBRTtBQUNqSyxTQUFLLEdBQUcsR0FBRyxNQUFNLEtBQUssR0FBRyxJQUFJLEVBQUUsTUFBTTtBQUFHLFFBQUksSUFBSSxNQUFNLEVBQUUsR0FBR0EsT0FBTSxLQUFLLEdBQUcsRUFBRSxNQUFNLE1BQU0sS0FBSyxFQUFFLE9BQU8sQ0FBQztBQUFHLFFBQUksRUFBRyxNQUFLLElBQUksRUFBRSxHQUFHLE9BQU8sQ0FBQyxHQUFHLElBQUksR0FBRyxHQUFHLEVBQUUsTUFBTSxNQUFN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Q0FBQyxJQUFJLE1BQUssRUFBRSxHQUFHLElBQUksSUFBSTtBQUFNLFVBQUksSUFBSSxNQUFLO0FBQUUsVUFBRSxHQUFHLEdBQUcsS0FBSyxHQUFHLEVBQUUsTUFBTSxNQUFNLEtBQUssRUFBRSxJQUFJLEdBQUcsSUFBSSxFQUFFLENBQUM7QUFBRyxhQUFLLEdBQUcsR0FBRyxNQUFNLEtBQUssR0FBRyxJQUFJLEVBQUUsT0FBTyxJQUFJLENBQUM7QUFBRyxVQUFFLEdBQUcsR0FBRyxNQUFNLEVBQUUsR0FBRyxHQUFHLE1BQU0sSUFBSSxJQUFJLEdBQUcsR0FBRyxFQUFFLE1BQU0sTUFBTSxLQUFLLEVBQUUsUUFBUSxHQUFHLElBQUksRUFBRSxDQUFDO0FBQUEsTUFBRztBQUFFLFVBQUksU0FBUyxNQUFNLFlBQWEsU0FBUTtBQUFHLFdBQUssS0FBSztBQUFBLElBQUc7QUFDM1osTUFBRSwyQkFBMkI7QUFBb0IsTUFBRSwyQkFBMkI7QUFBZSxVQUFNLFFBQVEsR0FBRyxHQUFHLE9BQU8sUUFBUSxNQUFLLEdBQUc7QUFBRyxPQUFHLEdBQUcsS0FBSyxLQUFLLEtBQUssSUFBSSxHQUFHLElBQUksQ0FBQyxLQUFLLEtBQUssS0FBSyxNQUFLLE1BQUssS0FBSyxDQUFDLENBQUM7QUFBRyxNQUFFLFFBQVE7QUFBQSxFQUFHO0FBRTlOLE1BQUksS0FBSyxHQUFHO0FBQUUsVUFBTSxJQUFJLEtBQUssS0FBSyxNQUFNLEVBQUUsR0FBRyxJQUFJLEtBQUssS0FBSyxNQUFNLEVBQUUsR0FBRyxJQUFJLEtBQUssS0FBSyxLQUFLLE1BQU0sRUFBRSxHQUFHLElBQUksS0FBSyxJQUFJLEtBQUssTUFBTSxFQUFFO0FBQUcsT0FBRyxHQUFHLEdBQUcsR0FBRyxHQUFHLEdBQUcsS0FBSyxJQUFJLEtBQUssSUFBSSxJQUFJLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxFQUFFLElBQUksR0FBRyxJQUFJLEtBQUksS0FBSSxHQUFHLENBQUMsQ0FBQyxDQUFDO0FBQUcsTUFBRSxHQUFHLGFBQWEsS0FBSyxLQUFLLEtBQUssRUFBRSxHQUFHLEtBQUssS0FBSyxFQUFFLElBQUksRUFBRSxHQUFHLEVBQUUsTUFBTSxLQUFLLE1BQU0sSUFBSSxFQUFFLEdBQUcsS0FBSyxFQUFFLElBQUksR0FBRyxJQUFJLEdBQUcsSUFBSSxNQUFLLEtBQUksR0FBRyxFQUFFLENBQUM7QUFBRyxNQUFFLEtBQUs7QUFBRyxNQUFFLFVBQVU7QUFBRyxNQUFFLEtBQUssR0FBRyxHQUFHLEdBQUcsQ0FBQztBQUFHLE1BQUUsS0FBSztBQUFHLE1BQUUsZUFBZSxHQUFHLElBQUksTUFBSyxHQUFHLEdBQUc7QUFBRyxZQUFRLEdBQUcsQ0FBQztBQUFHLE1BQUUsUUFBUTtBQUFBLEVBQUc7QUFDbGQ7QUFHQSxJQUFNLE1BQU0sQ0FBQyxDQUFDLE1BQU0sRUFBRSxHQUFHLENBQUMsTUFBTSxHQUFHLEdBQUcsQ0FBQyxNQUFNLEdBQUcsR0FBRyxDQUFDLE1BQU0sR0FBRyxHQUFHLENBQUMsTUFBTSxHQUFHLEdBQUcsQ0FBQyxNQUFNLEdBQUcsR0FBRyxDQUFDLEtBQUssR0FBRyxHQUFHLENBQUMsTUFBTSxHQUFHLEdBQUcsQ0FBQyxLQUFLLEdBQUcsQ0FBQztBQUM3SCxJQUFNLE9BQU8sT0FBSztBQUFFLE1BQUksSUFBSTtBQUFHLFNBQU8sSUFBSSxJQUFJLFNBQVMsS0FBSyxJQUFJLElBQUksSUFBSSxDQUFDLEVBQUUsQ0FBQyxFQUFHO0FBQUssUUFBTSxDQUFDLEdBQUcsQ0FBQyxJQUFJLElBQUksQ0FBQyxHQUFHLENBQUMsR0FBRyxDQUFDLElBQUksSUFBSSxJQUFJLENBQUM7QUFBRyxTQUFPLEtBQUssR0FBRyxHQUFHLE9BQU8sSUFBSSxNQUFNLElBQUksRUFBRSxDQUFDO0FBQUc7QUFDN0ssSUFBTSxZQUFZLE9BQUs7QUFBRSxNQUFJLElBQUk7QUFBRyxXQUFTLElBQUksSUFBSSxLQUFLLEdBQUcsSUFBSyxNQUFLLEtBQUssSUFBSSxJQUFJLEtBQUk7QUFBRyxTQUFPLElBQUk7QUFBRztBQUN6RyxJQUFNLE9BQU8sT0FBSztBQUFFLE1BQUksS0FBSyxLQUFLLEtBQUs7QUFBSyxXQUFTLElBQUksR0FBRyxJQUFJLElBQUksS0FBSztBQUFFLFVBQU0sS0FBSyxLQUFLLE1BQU07QUFBRyxjQUFVLENBQUMsSUFBSSxJQUFJLEtBQUssSUFBSSxLQUFLO0FBQUEsRUFBRztBQUFFLFNBQU87QUFBSTtBQUNySixJQUFNLE9BQU8sQ0FBQztBQUFHLElBQU0sTUFBTSxPQUFLLEtBQUssQ0FBQyxNQUFNLEtBQUssQ0FBQztBQUNwRCxJQUFNLE1BQU0sQ0FBQyxHQUFHLEdBQUcsR0FBRyxPQUFPLElBQUksSUFBSSxRQUFRO0FBQUUsTUFBSSxJQUFJO0FBQUcsYUFBVyxDQUFDLEdBQUcsQ0FBQyxLQUFLLElBQUksSUFBSSxDQUFDLEdBQUcsR0FBRyxPQUFPLENBQUMsQ0FBQyxHQUFHO0FBQUUsTUFBRSxHQUFHLEdBQUcsSUFBSSxJQUFJLE9BQU8sS0FBSSxHQUFHLEVBQUUsR0FBRyxRQUFRLE1BQU0sS0FBSyxFQUFFLENBQUM7QUFBRyxTQUFLLEVBQUU7QUFBQSxFQUFRO0FBQUU7QUFDekwsU0FBUyxRQUFRLEdBQUcsR0FBRztBQUNyQixRQUFNLElBQUksVUFBVSxDQUFDLEdBQUcsS0FBSyxJQUFJLE9BQU8sSUFBSTtBQUFLLE1BQUksSUFBSSxHQUFHO0FBQUUsTUFBRSxLQUFLO0FBQUcsV0FBTyxHQUFHLEVBQUU7QUFBRyxNQUFFLFFBQVE7QUFBRztBQUFBLEVBQVE7QUFDNUcsSUFBRSxLQUFLO0FBQUcsSUFBRSxVQUFVO0FBQUcsSUFBRSxLQUFLLE1BQU0sR0FBRyxJQUFJLENBQUM7QUFBRyxJQUFFLEtBQUs7QUFBRyxTQUFPLEdBQUcsQ0FBQztBQUFHLElBQUUsUUFBUTtBQUNuRixNQUFJLElBQUksSUFBSTtBQUFFLE1BQUUsS0FBSztBQUFHLE1BQUUsVUFBVTtBQUFHLE1BQUUsS0FBSyxNQUFNLEdBQUcsSUFBSSxFQUFFO0FBQUcsTUFBRSxLQUFLO0FBQUcsUUFBSSxHQUFHLEdBQUcsRUFBRSxJQUFJLEVBQUU7QUFBRyxRQUFJLEdBQUcsR0FBRyxFQUFFLElBQUksRUFBRTtBQUFHLGFBQVMsSUFBSSxHQUFHLElBQUksSUFBSSxJQUFLLEtBQUksR0FBRyxHQUFHLEVBQUUsTUFBTSxLQUFLLElBQUksS0FBSyxNQUFNLElBQUk7QUFBRyxRQUFJLEdBQUcsSUFBSSxFQUFFLEtBQUssRUFBRTtBQUFHLFFBQUksR0FBRyxJQUFJLEVBQUUsSUFBSSxJQUFJO0FBQ3hPLFFBQUksR0FBRyxJQUFJLEVBQUUsT0FBTyxJQUFJLEVBQUU7QUFBRyxRQUFJLEdBQUcsSUFBSSxFQUFFLE1BQU0sRUFBRTtBQUFHLFFBQUksR0FBRyxJQUFJLEVBQUUsT0FBTyxJQUFJLEVBQUU7QUFBRyxRQUFJLEdBQUcsSUFBSSxFQUFFLElBQUksRUFBRTtBQUFHLFFBQUksR0FBRyxJQUFJLEVBQUUsS0FBSyxFQUFFO0FBQUcsYUFBUyxJQUFJLElBQUksSUFBSSxJQUFJLElBQUssS0FBSSxHQUFHLEdBQUcsRUFBRSxPQUFPLEtBQUssSUFBSSxNQUFNLE1BQU0sSUFBSTtBQUFHLFFBQUksR0FBRyxJQUFJLEVBQUUsS0FBSyxFQUFFO0FBQUcsTUFBRSxRQUFRO0FBQUEsRUFBRztBQUNsUCxNQUFJLE1BQU0sSUFBSSxJQUFJO0FBQUUsVUFBTSxJQUFJLEdBQUcsR0FBRyxLQUFLLEtBQUssR0FBRyxHQUFHLElBQUksRUFBRSxxQkFBcUIsR0FBRyxJQUFJLElBQUksR0FBRyxDQUFDO0FBQUcsTUFBRSxhQUFhLEdBQUcsSUFBSSxJQUFJLENBQUMsQ0FBQztBQUFHLE1BQUUsYUFBYSxHQUFHLElBQUksSUFBSSxNQUFLLENBQUMsQ0FBQztBQUFHLE1BQUUsWUFBWTtBQUFHLE1BQUUsU0FBUyxNQUFNLElBQUksSUFBSSxJQUFJLEVBQUU7QUFBRyxNQUFFLFlBQVksSUFBSSxJQUFJLENBQUM7QUFBRyxNQUFFLFNBQVMsTUFBTSxJQUFJLEdBQUcsSUFBSSxDQUFDO0FBQUEsRUFBRztBQUNuUjtBQUNBLElBQU0sT0FBTyxJQUFJLEVBQUUsU0FBUyxDQUFDLEtBQUssS0FBSyxHQUFHLEdBQUcsSUFBRztBQUNoRCxJQUFNLEtBQUssRUFBRSxHQUFHLEdBQUcsR0FBRyxNQUFLLEdBQUcsTUFBSyxHQUFHLE1BQUssR0FBRyxNQUFLLEdBQUcsTUFBSyxHQUFHLE1BQUssR0FBRyxLQUFJO0FBQzFFLFNBQVMsT0FBTyxHQUFHLEdBQUc7QUFDcEIsUUFBTSxPQUFPLENBQUMsSUFBSSxHQUFHLEtBQUssTUFBTTtBQUFFLFVBQU0sS0FBSyxJQUFJLEtBQUssQ0FBQyxHQUFHLElBQUksR0FBRyxHQUFHLElBQUksS0FBSyxHQUFFLEdBQUcsSUFBSSxHQUFHLEdBQUcsS0FBSyxLQUFJLEtBQUssS0FBSSxHQUFHO0FBQUcsTUFBRSxLQUFLO0FBQUcsTUFBRSxVQUFVLElBQUksSUFBSSxLQUFLLEVBQUU7QUFBRyxNQUFFLElBQUksSUFBSSxFQUFFLElBQUksQ0FBQyxDQUFDO0FBQUcsTUFBRSxRQUFRO0FBQUEsRUFBRztBQUM5TCxPQUFLLEVBQUUsSUFBSSxTQUFPLEVBQUUsR0FBRyxtQkFBbUIsS0FBSyxFQUFFLElBQUksRUFBRSxHQUFHLFFBQVEsTUFBTSxJQUFJLElBQUksQ0FBQyxDQUFDO0FBQUcsT0FBSyxFQUFFLElBQUksU0FBTyxFQUFFLEdBQUcsSUFBSSxDQUFDLEdBQUcsS0FBSyxFQUFFLElBQUksRUFBRSxNQUFNLElBQUksSUFBSSxDQUFDLENBQUM7QUFDako7QUFBRSxVQUFNLEtBQUssSUFBSSxFQUFFLE1BQU0sRUFBRSxJQUFJO0FBQUssTUFBRSxLQUFLO0FBQUcsTUFBRSxVQUFVLEtBQUssRUFBRSxHQUFHO0FBQUcsVUFBTSxJQUFJLE9BQU9FLE9BQU0sR0FBRyxHQUFHLEtBQUssTUFBSyxLQUFLLEtBQUksR0FBRztBQUFHLE9BQUcsR0FBRyxHQUFHLEdBQUcsSUFBSSxHQUFHLEdBQUcsSUFBSSxFQUFFLFNBQVNBLElBQUcsR0FBRyxJQUFJLEVBQUUsYUFBYUEsSUFBRyxDQUFDO0FBQzdMLGVBQVcsQ0FBQyxHQUFHLEdBQUcsQ0FBQyxLQUFLLEdBQUksTUFBSyxHQUFHLEdBQUcsR0FBRyxDQUFDLEdBQUcsR0FBRyxDQUFDLEdBQUcsR0FBRyxHQUFHLEdBQUcsS0FBSyxHQUFHLENBQUMsSUFBSSxNQUFLLEtBQUssR0FBRyxDQUFDLElBQUksTUFBSyxJQUFJLENBQUM7QUFDdkcsZUFBV0MsT0FBTSxJQUFJO0FBQUUsWUFBTSxJQUFJLEdBQUdBLEdBQUUsR0FBRyxJQUFJLEtBQUssR0FBR0EsR0FBRSxHQUFHLElBQUksR0FBRyxHQUFHLEdBQUcsSUFBSSxHQUFFLEdBQUcsSUFBSSxHQUFHLEdBQUcsSUFBSSxNQUFLLElBQUksTUFBSyxHQUFHO0FBQUcsVUFBSSxLQUFLLEVBQUc7QUFBVSxZQUFNLElBQUksS0FBSyxNQUFLLEdBQUcsQ0FBQztBQUFHLFFBQUUsS0FBSztBQUFHLFFBQUUsZUFBZSxNQUFNLElBQUksR0FBRztBQUFHLFlBQU0sR0FBRyxHQUFHLEdBQUcsRUFBRSxHQUFHLEVBQUUsR0FBRyxFQUFFLElBQUksR0FBRyxFQUFFLElBQUksR0FBRyxHQUFHLElBQUksSUFBSSxNQUFNLENBQUMsR0FBRyxHQUFHLENBQUM7QUFBRyxRQUFFLEdBQUcsRUFBRSxHQUFHLEVBQUUsR0FBRyxFQUFFLEtBQUssRUFBRSxNQUFNLElBQUksRUFBRSxHQUFHLFFBQVEsTUFBTSxPQUFPLEdBQUcsS0FBSyxFQUFFLElBQUksSUFBSSxTQUFTLENBQUM7QUFBRyxRQUFFLFFBQVE7QUFBQSxJQUFHO0FBQzdYLE1BQUUsUUFBUTtBQUFBLEVBQUc7QUFDZixPQUFLLEVBQUUsS0FBSyxTQUFPLEVBQUUsR0FBRyxnQkFBZ0IsS0FBSyxFQUFFLEtBQUssRUFBRSxHQUFHLFFBQVEsTUFBTSxJQUFJLElBQUksQ0FBQyxDQUFDO0FBQUcsT0FBSyxFQUFFLElBQUksTUFBTSxLQUFLLEdBQUcsR0FBRyxPQUFPLEtBQUssRUFBRSxJQUFJLEtBQUssSUFBSSxFQUFFLENBQUM7QUFDOUk7QUFBRSxVQUFNLEtBQUssSUFBSSxFQUFFLElBQUksR0FBRyxLQUFLLENBQUMsR0FBRyxHQUFHLEdBQUcsR0FBRyxDQUFDLEVBQUUsSUFBSSxPQUFLLEdBQUcsR0FBRyxLQUFLLElBQUksTUFBSyxLQUFLLElBQUksT0FBTSxNQUFLLEdBQUcsQ0FBQyxHQUFHLElBQUksR0FBRyxHQUFHLElBQUksS0FBSyxHQUFFO0FBQUcsTUFBRSxLQUFLO0FBQUcsTUFBRSxVQUFVLElBQUksSUFBSSxLQUFLLENBQUM7QUFBRyxZQUFRLEdBQUcsR0FBRyxNQUFNLEtBQUssR0FBRyxFQUFFLE1BQU0sTUFBTSxFQUFFLEdBQUcsQ0FBQztBQUFHLE1BQUUsUUFBUTtBQUFBLEVBQUc7QUFDdE8sT0FBSyxFQUFFLElBQUksU0FBTyxFQUFFLEdBQUcsSUFBSSxFQUFFLEdBQUcsS0FBSyxFQUFFLElBQUksRUFBRSxNQUFNLElBQUksSUFBSSxDQUFDLENBQUM7QUFBRyxPQUFLLEVBQUUsS0FBSyxTQUFPLEVBQUUsR0FBRyxlQUFlLEtBQUssRUFBRSxLQUFLLEVBQUUsR0FBRyxRQUFRLE1BQU0sSUFBSSxJQUFJLENBQUMsQ0FBQztBQUNoSjtBQUFFLFVBQU0sS0FBSyxJQUFJLEVBQUUsT0FBTyxDQUFDO0FBQUcsTUFBRSxLQUFLO0FBQUcsTUFBRSxlQUFlLEdBQUcsR0FBRyxJQUFJLEtBQUssS0FBSSxHQUFHO0FBQUcsWUFBUSxHQUFHLEdBQUcsS0FBSyxFQUFFLElBQUk7QUFBRyxNQUFFLFFBQVE7QUFBRyxRQUFJLElBQUksR0FBSSxNQUFLLFFBQVEsQ0FBQyxHQUFHLE1BQU0sU0FBUyxHQUFHLEdBQUcsR0FBRyxNQUFNLElBQUksRUFBRSxPQUFPLEtBQUssSUFBSSxJQUFJLENBQUM7QUFBQSxRQUFRLE1BQUssUUFBUSxDQUFDLElBQUksTUFBTTtBQUFFLFlBQU0sS0FBSyxFQUFFLE9BQU8sS0FBSyxJQUFJLE1BQU0sSUFBSSxJQUFJLEVBQUU7QUFBRyxVQUFJLElBQUk7QUFBRyxpQkFBVyxDQUFDLEdBQUcsQ0FBQyxLQUFLLElBQUk7QUFBRSxjQUFNLEtBQUssTUFBTSxPQUFPLEVBQUUsS0FBSyxJQUFJLEVBQUUsT0FBTyxDQUFDLElBQUksRUFBRSxPQUFPO0FBQWEsbUJBQVcsTUFBTSxHQUFHO0FBQUUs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RSxVQUFNLElBQUksSUFBSUEsR0FBRSxHQUFHLElBQUksR0FBRyxHQUFHLEdBQUdBLEdBQUUsR0FBRyxHQUFHQSxHQUFFLElBQUksR0FBRTtBQUFHLFFBQUksS0FBSyxLQUFLQSxRQUFPLEtBQU07QUFBVSxVQUFNLElBQUksS0FBSyxNQUFLLEdBQUcsQ0FBQztBQUFHLE1BQUUsS0FBSztBQUFHLE1BQUUsZUFBZSxNQUFNLElBQUksR0FBRztBQUFHLE1BQUUsVUFBVSxFQUFFLElBQUksS0FBSyxHQUFHLEVBQUUsSUFBSSxLQUFLLENBQUM7QUFBRyxNQUFFLE1BQU0sR0FBRyxDQUFDO0FBQUcsTUFBRSxVQUFVLENBQUMsS0FBSyxHQUFHLENBQUMsS0FBSyxDQUFDO0FBQUcsT0FBRyxHQUFHLEdBQUcsR0FBRyxJQUFJLElBQUksR0FBRyxJQUFJLEVBQUUsT0FBTyxFQUFFLFNBQVMsRUFBRSxPQUFPLEdBQUcsSUFBSSxFQUFFLFFBQVEsRUFBRSxPQUFPLEVBQUUsU0FBUyxFQUFFLE1BQU0sQ0FBQztBQUFHLE1BQUUsR0FBRyxFQUFFLEdBQUcsS0FBSyxHQUFHLEtBQUssR0FBRyxFQUFFLE1BQU0sTUFBTSxLQUFLLEVBQUUsT0FBTyxFQUFFLEtBQUssRUFBRSxJQUFJLElBQUksU0FBUyxDQUFDO0FBQUcsUUFBSSxFQUFFLFFBQVEsRUFBRSxLQUFNLE1BQUssR0FBRyxFQUFFLE9BQU8sR0FBRyxRQUFRLEdBQUcsTUFBTSxLQUFLLElBQUksS0FBSyxHQUFHLElBQUksRUFBRSxPQUFPLEVBQUUsS0FBSyxFQUFFLE9BQU8sRUFBRSxTQUFTLEVBQUUsS0FBSztBQUFHLE1BQUUsUUFBUTtBQUFBLEVBQUc7QUFDcmxCLFFBQU0sSUFBSSxLQUFLLElBQUksV0FBVyxFQUFFLEdBQUcsSUFBSSxlQUFlLEVBQUUsSUFBSSxNQUFNLENBQUMsSUFBSSxLQUFLLENBQUMsR0FBRyxJQUFJLEdBQUcsR0FBRyxLQUFLLEtBQUksS0FBSyxNQUFLLEdBQUc7QUFBRyxNQUFJLElBQUksS0FBSyxTQUFTLGdCQUFpQixJQUFHLEdBQUcsSUFBSSxXQUFXLEVBQUUsSUFBSSxLQUFLLElBQUksS0FBSyxLQUFLLEdBQUcsS0FBSyxHQUFHLEtBQUssTUFBTSxJQUFJLElBQUksQ0FBQyxHQUFHLEdBQUc7QUFDN08sSUFBRSxRQUFRO0FBQ1o7QUFDQSxTQUFTLFFBQVEsR0FBRyxHQUFHO0FBQ3JCLFFBQU0sT0FBTyxHQUFHLEdBQUcsSUFBSSxLQUFLLE1BQUssRUFBRSxHQUFHLE9BQU8sR0FBRyxHQUFHLElBQUksS0FBSyxLQUFJLEVBQUUsR0FBRyxNQUFNLEdBQUcsR0FBRyxLQUFLLE1BQUssS0FBSyxJQUFHLEtBQUssSUFBSSxHQUFHLEdBQUcsSUFBSSxLQUFLLEtBQUksRUFBRSxJQUFJLEtBQUssS0FBSyxLQUFLLElBQUksS0FBSyxHQUFHLEdBQUcsT0FBTyxRQUFRLElBQUksR0FBRyxHQUFHLElBQUksS0FBSyxNQUFLLEVBQUUsSUFBSSxHQUFHLEdBQUcsS0FBSyxNQUFLLEtBQUssS0FBSSxFQUFFO0FBQzNPLFFBQU0sR0FBRyxHQUFHLE9BQU8sSUFBSSxrQkFBa0IsT0FBTyxJQUFJLGNBQWMsRUFBRTtBQUVwRTtBQUFFLFVBQU0sSUFBSSxHQUFHLEdBQUcsS0FBSyxLQUFJLEtBQUssR0FBRyxLQUFLLElBQUksR0FBRyxHQUFHLElBQUksS0FBSyxLQUFJLEdBQUc7QUFBSSxRQUFJLElBQUksR0FBRztBQUFFLFFBQUUsS0FBSztBQUFHLFFBQUUsZUFBZTtBQUFHLFFBQUUsVUFBVSxJQUFJLElBQUksS0FBSyxFQUFFO0FBQUcsU0FBRyxHQUFHLEtBQUssS0FBSyxLQUFLLElBQUksSUFBSSxJQUFJLEVBQUUsV0FBVyxHQUFHLElBQUksRUFBRSxXQUFXLENBQUM7QUFBRyxZQUFNLFFBQVEsTUFBTSxJQUFJLEtBQUssSUFBSSxJQUFJLEtBQUssQ0FBQyxJQUFJLElBQUcsSUFBSSxDQUFDLElBQUksTUFBTSxJQUFJLEtBQUssSUFBSSxJQUFJLEtBQUssQ0FBQyxJQUFJLElBQUcsSUFBSSxDQUFDLEdBQUcsTUFBTSxNQUFNLElBQUksS0FBSyxJQUFJLElBQUksS0FBSyxJQUFHLElBQUksQ0FBQztBQUFHLFNBQUcsR0FBRyxLQUFLLEtBQUssSUFBSSxJQUFJLEdBQUcsSUFBSSxJQUFJLENBQUMsSUFBSSxJQUFJLEVBQUUsR0FBRyxJQUFJLFFBQVEsR0FBRSxDQUFDLENBQUM7QUFBRyxRQUFFLEdBQUcsNEJBQVEsS0FBSyxLQUFLLEVBQUUsTUFBTSxNQUFNLEtBQUssRUFBRSxJQUFJLElBQUksU0FBUyxDQUFDO0FBQUcsUUFBRSxHQUFHLFFBQVEsS0FBSyxLQUFLLEVBQUUsTUFBTSxNQUFNLEtBQUssRUFBRSxPQUFPLENBQUM7QUFBRyxTQUFHLEdBQUcsS0FBSyxLQUFLLElBQUksSUFBSSxHQUFHLElBQUksSUFBSSxDQUFDLElBQUksSUFBSSxFQUFFLEdBQUcsSUFBSSxNQUFNLEdBQUUsQ0FBQyxDQUFDO0FBQUcsUUFBRSxHQUFHLFNBQVMsS0FBSyxLQUFLLEVBQUUsTUFBTSxNQUFNLEtBQUssRUFBRSxJQUFJLElBQUksU0FBUyxDQUFDO0FBQUcsUUFBRSxHQUFHLFFBQVEsS0FBSyxLQUFLLEVBQUUsTUFBTSxNQUFNLEtBQUssRUFBRSxPQUFPLENBQUM7QUFBRyxRQUFFLFlBQVksSUFBSSxFQUFFLElBQUk7QUFBRyxRQUFFLFNBQVMsS0FBSyxLQUFLLEdBQUcsRUFBRTtBQUFHLE9BQUMsR0FBRyxNQUFNLEdBQUcsT0FBTyxHQUFHLElBQUksRUFBRSxRQUFRLENBQUMsR0FBRyxNQUFNLEtBQUssR0FBRyxHQUFHLE1BQU0sSUFBSSxJQUFJLEtBQUssSUFBSSxFQUFFLEtBQUssQ0FBQztBQUFHLFFBQUUsUUFBUTtBQUFBLElBQUc7QUFBQSxFQUFFO0FBRW40QixNQUFJLE1BQU0sR0FBRztBQUFFLE1BQUUsS0FBSztBQUFHLE1BQUUsWUFBWSxJQUFJLEVBQUUsT0FBTztBQUFHLE1BQUUsU0FBUyxJQUFJLE1BQU0sS0FBSyxFQUFFO0FBQUcsTUFBRSxZQUFZLElBQUksRUFBRSxJQUFJO0FBQUcsTUFBRSxTQUFTLElBQUksTUFBTSxHQUFHLEVBQUU7QUFBRyxNQUFFLFVBQVU7QUFBRyxNQUFFLEtBQUssSUFBSSxNQUFNLEtBQUssRUFBRTtBQUFHLE1BQUUsS0FBSztBQUFHLFVBQU0sSUFBSSxNQUFNLENBQUMsSUFBSSxHQUFHLFFBQVEsQ0FBQyxhQUFhLGNBQWMsZUFBZTtBQUMzUSxVQUFNLFFBQVEsQ0FBQyxHQUFHLE1BQU07QUFBRSxZQUFNLElBQUksSUFBSTtBQUFHLFVBQUksS0FBSyxJQUFJLENBQUMsS0FBSyxLQUFLO0FBQVEsWUFBTSxJQUFJLE1BQU0sSUFBSSxLQUFLLElBQUksQ0FBQyxJQUFJLEdBQUc7QUFBRyxRQUFFLEtBQUs7QUFBRyxRQUFFLGVBQWU7QUFBRyxRQUFFLFVBQVUsR0FBRyxJQUFJLEVBQUU7QUFBRyxRQUFFLEdBQUcsR0FBRyxLQUFLLElBQUksSUFBSSxFQUFFLE1BQU0sSUFBSSxLQUFLLEVBQUUsR0FBRyxDQUFDO0FBQUcsUUFBRSxHQUFHLDZCQUE2QixHQUFHLEtBQUssSUFBSSxJQUFJLEVBQUUsTUFBTSxNQUFNLEtBQUssRUFBRSxNQUFNLENBQUM7QUFBRyxjQUFRLEdBQUcsR0FBRyxHQUFHLEtBQUssSUFBSSxHQUFHO0FBQUcsUUFBRSxRQUFRO0FBQUEsSUFBRyxDQUFDO0FBQUcsU0FBSyxHQUFHLEdBQUcsR0FBRyxLQUFLLEtBQUssSUFBSSxJQUFJLEVBQUUsS0FBSztBQUFHLE1BQUUsUUFBUTtBQUFBLEVBQUc7QUFFblosTUFBSSxPQUFPLEdBQUc7QUFBRSxVQUFNLENBQUMsSUFBSSxJQUFJLElBQUksRUFBRSxJQUFJLEtBQUssV0FBVyxHQUFHLElBQUksS0FBSyxNQUFNLElBQUksSUFBSSxHQUFHLElBQUksS0FBSyxNQUFNLElBQUksSUFBSSxHQUFHLElBQUksS0FBSyxLQUFLLE1BQU0sSUFBSSxJQUFJLEdBQUcsSUFBSSxLQUFLLEtBQUssTUFBTSxJQUFJLElBQUk7QUFBRyxPQUFHLEdBQUcsR0FBRyxHQUFHLEdBQUcsR0FBRyxJQUFJLE1BQU0sSUFBSSxJQUFJLEVBQUUsSUFBSSxFQUFFLFNBQVMsSUFBSSxDQUFDLEdBQUcsSUFBSSxJQUFJLElBQUksR0FBRyxLQUFLLEdBQUcsS0FBSyxJQUFJLENBQUM7QUFBRyxNQUFFLEtBQUs7QUFBRyxNQUFFLFVBQVU7QUFBRyxNQUFFLFVBQVUsR0FBRyxHQUFHLEdBQUcsR0FBRyxJQUFJLElBQUk7QUFBRyxNQUFFLEtBQUs7QUFBRyxNQUFFLGVBQWUsSUFBSSxHQUFHLE1BQU0sS0FBSSxNQUFLLEdBQUc7QUFBRyxVQUFNLElBQUksS0FBSyxLQUFLO0FBQU8sTUFBRSxVQUFVLEdBQUcsQ0FBQztBQUFHLE1BQUUsTUFBTSxHQUFHLENBQUM7QUFBRyxNQUFFLFVBQVUsQ0FBQyxNQUFNLENBQUMsSUFBSTtBQUFHLFdBQU8sR0FBRyxFQUFFO0FBQUcsTUFBRSxRQUFRO0FBQUcsTUFBRSxHQUFHLGFBQWEsSUFBSSxJQUFJLEdBQUcsSUFBSSxJQUFJLEdBQUcsRUFBRSxNQUFNLElBQUksS0FBSyxFQUFFLElBQUksSUFBSSxVQUFVLEdBQUcsR0FBRyxNQUFNLE1BQUssR0FBRyxHQUFHLEVBQUUsQ0FBQztBQUFBLEVBQUc7QUFDaG1CLE1BQUksT0FBTyxHQUFHO0FBQUUsVUFBTSxDQUFDLElBQUksSUFBSSxJQUFJLEVBQUUsSUFBSSxLQUFLLGVBQWUsR0FBRyxJQUFJLEtBQUssSUFBSSxNQUFNLElBQUksR0FBRyxJQUFJLEtBQUssSUFBSSxNQUFNLElBQUksR0FBRyxJQUFJLEtBQUssSUFBSSxLQUFLLE1BQU0sSUFBSSxHQUFHLElBQUksS0FBSyxJQUFJLEtBQUssTUFBTSxJQUFJO0FBQUcsT0FBRyxHQUFHLEdBQUcsR0FBRyxHQUFHLEdBQUcsS0FBSyxJQUFJLE9BQU8sSUFBSSxJQUFJLEVBQUUsU0FBUyxFQUFFLElBQUksSUFBSSxDQUFDLEdBQUcsSUFBSSxJQUFJLElBQUksSUFBSSxHQUFHLEdBQUc7QUFBRyxNQUFFLEdBQUcsaUJBQWlCLElBQUksSUFBSSxHQUFHLElBQUksSUFBSSxHQUFHLEVBQUUsTUFBTSxJQUFJLEtBQUssRUFBRSxJQUFJLElBQUksVUFBVSxHQUFHLElBQUksR0FBRyxNQUFNLEdBQUcsS0FBSSxHQUFHLEVBQUUsQ0FBQztBQUFHLE1BQUUsS0FBSztBQUFHLE1BQUUsVUFBVTtBQUFHLE1BQUUsS0FBSyxHQUFHLEdBQUcsR0FBRyxDQUFDO0FBQUcsTUFBRSxLQUFLO0FBQUcsTUFBRSxlQUFlLEdBQUcsTUFBTSxLQUFJLE1BQUssR0FBRztBQUFHLFVBQU0sSUFBSSxLQUFLLEtBQUs7QUFBTyxNQUFFLFVBQVUsR0FBRyxDQUFDO0FBQUcsTUFBRSxNQUFNLEdBQUcsQ0FBQztBQUFHLE1BQUUsVUFBVSxDQUFDLE1BQU0sQ0FBQyxJQUFJO0FBQUcsU0FBSyxHQUFHLENBQUM7QUFBRyxNQUFFLFFBQVE7QUFBQSxFQUFHO0FBQ2xsQjtBQUdBLElBQU0sS0FBSztBQUFYLElBQWlCLEtBQUssT0FBSyxRQUFRLElBQUk7QUFBdkMsSUFBMkMsT0FBTyxDQUFDLE9BQU8sT0FBTyxPQUFPLEtBQUs7QUFBN0UsSUFBZ0YsS0FBSztBQUNyRixTQUFTLFdBQVcsR0FBRyxHQUFHO0FBQ3hCLFFBQU0sSUFBSSxHQUFHLEdBQUcsSUFBSSxLQUFLLEdBQUUsR0FBRyxRQUFRLEdBQUcsR0FBRyxJQUFJLEtBQUssTUFBSyxHQUFHO0FBQUcsTUFBSSxJQUFJLEVBQUcsTUFBSyxHQUFHLENBQUM7QUFBRyxNQUFJLFFBQVEsRUFBRyxZQUFXLEdBQUcsQ0FBQztBQUNySCxNQUFJLFNBQVMsRUFBRztBQUFRLElBQUUsS0FBSztBQUFHLElBQUUsZUFBZSxNQUFNLElBQUksR0FBRztBQUFHLE1BQUksSUFBSSxHQUFHO0FBQUUsTUFBRSxZQUFZLElBQUksRUFBRSxFQUFFO0FBQUcsTUFBRSxTQUFTLE1BQU0sTUFBTSxJQUFJLEVBQUU7QUFBQSxFQUFHO0FBQUUsSUFBRSxlQUFlLElBQUk7QUFBTyxJQUFFLFVBQVUsSUFBSSxJQUFJLEtBQUssR0FBRztBQUNuTSxRQUFNLE1BQU0sS0FBSyxPQUFPLENBQUMsR0FBRyxNQUFNLElBQUksR0FBRyxHQUFHLEdBQUcsSUFBSSxHQUFFLEdBQUcsQ0FBQztBQUFHLFNBQU8sR0FBRyxHQUFHLEVBQUUsT0FBTyxLQUFLLElBQUksR0FBRyxLQUFLLElBQUksR0FBRyxLQUFLLE9BQU8sSUFBSSxHQUFHLENBQUMsS0FBSyxHQUFFLElBQUksQ0FBQyxDQUFDLEdBQUcsT0FBTyxJQUFJLEdBQUcsQ0FBQyxJQUFJLE9BQU0sSUFBSSxNQUFLLEtBQUksTUFBTSxPQUFLLEdBQUcsR0FBRyxHQUFHLENBQUMsSUFBSSxPQUFNLElBQUksTUFBSyxHQUFHLENBQUMsSUFBSSxNQUFLLElBQUksSUFBRyxHQUFHLEtBQUssTUFBTSxHQUFHLEdBQUcsR0FBRyxDQUFDLElBQUksTUFBSyxHQUFHLENBQUMsSUFBSSxNQUFLLEdBQUcsR0FBRyxPQUFPLEdBQUcsR0FBRyxHQUFHLENBQUMsR0FBRyxHQUFHLENBQUMsSUFBSSxLQUFJLEdBQUcsR0FBRyxNQUFNLElBQUksS0FBSyxJQUFJLEVBQUUsQ0FBQztBQUFHLElBQUUsUUFBUTtBQUMvVztBQUVBLFNBQVMsUUFBUSxHQUFHLEdBQUc7QUFBRSxRQUFNLElBQUksR0FBRyxHQUFHLElBQUksS0FBSyxLQUFJLEVBQUU7QUFBRyxNQUFJLEtBQUssTUFBTSxLQUFLLEVBQUc7QUFBUSxRQUFNLENBQUMsQ0FBQyxJQUFJLEtBQUssQ0FBQyxHQUFHLElBQUksT0FBTyxLQUFLLE1BQU0sSUFBSSxJQUFJLEtBQUksSUFBSSxLQUFLLElBQUksS0FBSyxDQUFDLEdBQUcsSUFBSSxLQUFLLE9BQU8sS0FBSyxDQUFDO0FBQUcsSUFBRSxZQUFZLElBQUksRUFBRSxnQkFBZ0I7QUFBRyxJQUFFLFNBQVMsSUFBSSxJQUFJLEdBQUcsSUFBSSxLQUFLLEdBQUcsSUFBSSxDQUFDLEdBQUcsS0FBSyxJQUFJLElBQUksS0FBSSxJQUFJLENBQUMsR0FBRyxLQUFLLElBQUksSUFBSSxDQUFDLENBQUM7QUFBRyxJQUFFLEdBQUcsR0FBRyxHQUFHLEdBQUcsRUFBRSxHQUFHLFFBQVEsTUFBTSxHQUFHLEtBQUssRUFBRSxJQUFJLEdBQUcsSUFBSSxHQUFHLEdBQUcsTUFBSyxNQUFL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QUFJLEtBQUssQ0FBQyxNQUFNLEtBQUssR0FBRyxDQUFDLEdBQUcsSUFBSSxJQUFJLENBQUM7QUFBRyxRQUFJLElBQUksR0FBRztBQUFFLFFBQUUsS0FBSztBQUFHLFFBQUUsVUFBVTtBQUFHLFFBQUUsT0FBTyxLQUFLLEdBQUc7QUFBRyxRQUFFLE9BQU8sSUFBSSxNQUFNLEdBQUc7QUFBRyxRQUFFLE9BQU8sR0FBRyxLQUFLLEVBQUU7QUFBRyxRQUFFLE9BQU8sS0FBSyxLQUFLLEVBQUU7QUFBRyxRQUFFLFVBQVU7QUFBRyxRQUFFLEtBQUs7QUFBRyxZQUFNLEdBQUcsR0FBRyxHQUFHO0FBQUcsUUFBRSxRQUFRO0FBQUcsUUFBRSxVQUFVO0FBQUcsUUFBRSxPQUFPLElBQUksTUFBTSxHQUFHO0FBQUcsUUFBRSxPQUFPLEdBQUcsS0FBSyxFQUFFO0FBQUcsUUFBRSxjQUFjLElBQUksRUFBRSxNQUFNO0FBQUcsUUFBRSxZQUFZO0FBQUcsUUFBRSxPQUFPO0FBQUEsSUFBRyxNQUFPLE9BQU0sR0FBRyxHQUFHLEdBQUc7QUFBQSxFQUFHO0FBQ2hkLE9BQUssUUFBUSxDQUFDLENBQUMsR0FBR0csT0FBTSxHQUFHLENBQUMsR0FBRyxNQUFNO0FBQUUsVUFBTSxJQUFJLElBQUksSUFBSSxLQUFLLElBQUksQ0FBQyxFQUFFLENBQUMsSUFBSSxNQUFLLE1BQU0sTUFBSyxJQUFJLEdBQUcsR0FBRyxJQUFJLEtBQUksSUFBSSxHQUFFLEtBQUssSUFBSSxHQUFHLEdBQUcsR0FBRyxJQUFJLEtBQUksR0FBRztBQUFJLFFBQUksS0FBSyxFQUFHO0FBQVEsVUFBTSxJQUFJLElBQUksQ0FBQyxHQUFHLElBQUksRUFBRSxHQUFHQSxPQUFNLE9BQU8sRUFBRSxJQUFJO0FBQUksT0FBRyxHQUFHLE1BQU0sSUFBSSxHQUFHLE1BQU0sSUFBSSxLQUFLLEdBQUcsR0FBRyxJQUFJLElBQUksSUFBSSxFQUFFLGFBQWEsQ0FBQyxHQUFHLElBQUksRUFBRSxhQUFhLENBQUMsQ0FBQztBQUFHLE1BQUUsR0FBR0EsT0FBTSxLQUFLLE1BQU0sSUFBSSxLQUFLLEdBQUcsRUFBRSxHQUFHLE9BQU8sTUFBTSxJQUFJLEtBQUssRUFBRSxJQUFJLElBQUksVUFBVSxHQUFHLEVBQUUsQ0FBQztBQUFBLEVBQUcsQ0FBQztBQUNyWjtBQUNBLElBQU0sUUFBUSxvQkFBSSxJQUFJO0FBQXRCLElBQXlCLEtBQUs7QUFDOUIsU0FBUyxLQUFLLEdBQUc7QUFBRSxNQUFJLElBQUksTUFBTSxJQUFJLENBQUM7QUFBRyxNQUFJLENBQUMsR0FBRztBQUFFLFFBQUksV0FBVyxLQUFLLElBQUksS0FBSyxFQUFFO0FBQUcsVUFBTSxJQUFJLEdBQUcsQ0FBQztBQUFHLFVBQU0sSUFBSSxFQUFFLFdBQVcsSUFBSTtBQUFHLE1BQUUsTUFBTSxJQUFJLEVBQUU7QUFBRyxVQUFNLEdBQUcsSUFBSSxDQUFDLEdBQUcsTUFBTSxZQUFZLE1BQU0sS0FBSztBQUFBLEVBQUc7QUFBRSxTQUFPO0FBQUc7QUFDbE4sU0FBUyxLQUFLLEdBQUcsR0FBRyxLQUFLLEdBQUc7QUFDMUIsUUFBTSxPQUFPLEdBQUcsR0FBRyxPQUFPLElBQUksS0FBSyxJQUFJLEdBQUcsR0FBRyxNQUFNLE1BQU0sR0FBRyxJQUFJLEtBQUssTUFBTSxJQUFJLEdBQUcsS0FBSyxNQUFNLElBQUk7QUFDakcsYUFBVyxLQUFLLE9BQU87QUFBRSxRQUFJLEtBQUssSUFBSSxFQUFFLElBQUksTUFBTSxJQUFJLENBQUMsSUFBSSxLQUFLLE9BQU8sS0FBSyxJQUFJLEVBQUUsSUFBSSxNQUFNLElBQUksQ0FBQyxJQUFJLEtBQUssSUFBSztBQUM3RyxNQUFFLEtBQUs7QUFBRyxNQUFFLFVBQVUsRUFBRSxHQUFHLEVBQUUsQ0FBQztBQUFHLFVBQU0sSUFBSSxJQUFJLE1BQU0sS0FBSyxNQUFNLEVBQUUsSUFBSSxHQUFHLEVBQUUsSUFBSSxDQUFDLEdBQUcsSUFBSSxFQUFFLE1BQU0sWUFBWSxJQUFJLEdBQUcsR0FBRyxNQUFNLE9BQU0sTUFBTSxNQUFLLE1BQU0sT0FBTSxNQUFNLElBQUc7QUFBRyxNQUFFLGVBQWUsTUFBTSxJQUFJLEdBQUc7QUFBRyxNQUFFLFVBQVUsS0FBSyxHQUFHO0FBQUcsVUFBTSxJQUFJLEtBQUssTUFBSyxHQUFHLENBQUM7QUFBRyxNQUFFLE1BQU0sR0FBRyxDQUFDO0FBQUcsTUFBRSxVQUFVLE1BQU0sSUFBSTtBQUM1UixVQUFNLFFBQVEsT0FBTyxJQUFJLElBQUksSUFBSSxLQUFLLENBQUMsSUFBSTtBQUFHLE1BQUUsS0FBSztBQUFHLE1BQUUsVUFBVTtBQUFHLE1BQUUsVUFBVSxHQUFHLEdBQUcsSUFBSSxJQUFJLEtBQUs7QUFBRyxNQUFFLEtBQUs7QUFBRyxRQUFJLElBQUksSUFBSSxJQUFJLElBQUksR0FBSSxPQUFNLEdBQUcsSUFBSSxFQUFFLENBQUMsR0FBRyxFQUFFLE1BQU0sWUFBWSxNQUFNLEtBQUs7QUFBQSxTQUFRO0FBQUUsUUFBRSx3QkFBd0I7QUFBUSxRQUFFLFVBQVUsS0FBSyxFQUFFLENBQUMsR0FBRyxHQUFHLEdBQUcsSUFBSSxFQUFFO0FBQUEsSUFBRztBQUFFLE1BQUUsUUFBUTtBQUMzUixRQUFJLE1BQU0sUUFBUSxPQUFPLEVBQUcsSUFBRyxHQUFHLEtBQUssS0FBSyxLQUFLLElBQUksS0FBSyxJQUFJLElBQUksTUFBTSxJQUFJLElBQUksSUFBSSxHQUFHLEVBQUU7QUFBRyxNQUFFLFFBQVE7QUFBQSxFQUFHO0FBQzdHO0FBRU8sU0FBUyxZQUFZLEtBQUssTUFBTTtBQUNyQyxRQUFNLElBQUksSUFBSSxRQUFRLElBQUksSUFBSSxRQUFRLElBQUksSUFBSSxNQUFNLE1BQU0sT0FBTyxDQUFDO0FBQUcsSUFBRSxLQUFLO0FBQzVFLElBQUUsWUFBWTtBQUFXLElBQUUsU0FBUyxHQUFHLEdBQUcsSUFBSSxPQUFPLElBQUksTUFBTTtBQUMvRCxJQUFFLE1BQU0sR0FBRyxDQUFDO0FBQUcsSUFBRSxVQUFVLEtBQUssR0FBRztBQUFHLElBQUUsTUFBTSxJQUFJLEdBQUcsSUFBSSxDQUFDO0FBQUcsSUFBRSxVQUFVLENBQUMsSUFBSSxHQUFHLENBQUMsSUFBSSxDQUFDO0FBQ3ZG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QUFPLENBQUMsS0FBSyxJQUFJLEdBQUcsRUFBRSxJQUFJLE1BQU0sS0FBSyxJQUFJLEdBQUcsRUFBRSxJQUFJLE1BQU0sS0FBSyxJQUFJLEdBQUcsRUFBRSxJQUFJLE1BQU0sS0FBSyxJQUFJLEdBQUcsRUFBRSxJQUFJLElBQUk7QUFBQSxFQUMxRztBQUNBLFFBQU0sT0FBT0EsS0FBSSxRQUFRLEVBQUUsTUFBTSxDQUFDLEdBQUcsR0FBRyxFQUFFLE9BQU8sRUFBRSxNQUFNLENBQUMsR0FBRyxDQUFDO0FBQzlELE1BQUksQ0FBQyxJQUFJLElBQUksSUFBSSxFQUFFLElBQUksU0FBU0EsS0FBSSxRQUFRLEdBQUcsTUFBTSxHQUFHLE1BQU0sSUFBSTtBQUNsRSxPQUFLLEtBQUssTUFBTSxLQUFLLElBQUksSUFBSSxLQUFLLENBQUMsQ0FBQyxDQUFDO0FBQ3JDLE9BQUssS0FBSyxNQUFNLEtBQUssSUFBSSxJQUFJLEtBQUssQ0FBQyxDQUFDLENBQUM7QUFDckMsT0FBSyxLQUFLLEtBQUssS0FBSyxJQUFJLElBQUksS0FBSyxDQUFDLENBQUMsQ0FBQztBQUNwQyxPQUFLLEtBQUssS0FBSyxLQUFLLElBQUksSUFBSSxLQUFLLENBQUMsQ0FBQyxDQUFDO0FBQ3BDLFFBQU0sSUFBSSxLQUFLLElBQUksR0FBRyxLQUFLLEVBQUUsR0FBRyxJQUFJLEtBQUssSUFBSSxHQUFHLEtBQUssRUFBRTtBQUN2RCxRQUFNLFNBQVMsTUFBTSxJQUFJLEtBQUssSUFBSSxHQUFHLEdBQUdDLE9BQU0sT0FBTyxXQUFXLElBQUk7QUFFcEUsUUFBTSxVQUFVLElBQUksVUFBVSxDQUFDLEtBQUssR0FBRyxHQUFHLEtBQUssQ0FBQyxLQUFLLEtBQUssQ0FBQyxLQUFLLEdBQUcsQ0FBQztBQUNwRSxFQUFBQSxLQUFJLGFBQWEsUUFBUSxTQUFTLENBQUMsQ0FBQztBQUNwQyxRQUFNLE1BQU0sVUFBVUEsTUFBSyxFQUFFLE9BQU8sRUFBRSxRQUFRLFFBQVEsU0FBUyxFQUFFLElBQUksQ0FBQztBQUN0RSxNQUFJLFVBQVU7QUFDZCxNQUFJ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QUFFekIsSUFBTSxZQUFZLE1BQU07QUFBQztBQUN6QixJQUFNLFlBQVksT0FBSztBQUVoQixJQUFNSSxRQUFPLFVBQVUsTUFBTSxFQUFFLEdBQVMsTUFBTSxVQUFVLElBQUksVUFBVSxPQUFPLElBQUksT0FBTyxRQUFRLElBQUksT0FBTyxJQUFVLEtBQUssUUFBUSxFQUFFLEdBQVMsTUFBTSxPQUFPLFNBQWUsS0FBSyxPQUFPLE1BQU0sS0FBSyxFQUFFLElBQVUsSUFBSTtBQUNoTixTQUFTQyxhQUFZLEtBQUssTUFBTUMsU0FBUTtBQUM3QyxNQUFJLENBQUMsS0FBSztBQUFFLElBQU0sWUFBWSxLQUFLLE1BQU1BLE9BQU07QUFBRyxjQUFVLEtBQUssSUFBSTtBQUFHLGNBQVUsS0FBSyxJQUFJO0FBQUcsaUJBQWEsS0FBSyxNQUFNLFVBQVUsTUFBTSxjQUFjLElBQUk7QUFBRztBQUFBLEVBQVE7QUFDbkssUUFBTSxJQUFJLElBQUksR0FBRyxJQUFJO0FBQ3JCLE1BQUksQ0FBQyxHQUFHO0FBQUUsUUFBSSxPQUFPLFlBQWtCLEtBQUs7QUFBWSxRQUFJLE9BQU8sU0FBUyxHQUFHLEdBQUcsSUFBSSxPQUFPLElBQUksTUFBTTtBQUFHLGNBQVUsS0FBSyxJQUFJO0FBQUcsY0FBVSxLQUFLLElBQUk7QUFBRyxpQkFBYSxLQUFLLE1BQU0sVUFBVSxNQUFNLGNBQWMsSUFBSTtBQUFHO0FBQUEsRUFBUTtBQUMzTixXQUFTLEtBQVcsS0FBSyxZQUFZLEVBQUUsTUFBTSxNQUFZLFlBQVksS0FBSyxFQUFFLFdBQVdBLE9BQU0sQ0FBQztBQUM5RixZQUFVLEtBQUssSUFBSTtBQUNuQixZQUFVLEtBQUssSUFBSTtBQUNuQixlQUFhLEtBQUssTUFBTSxVQUFVLE1BQU0sY0FBYyxJQUFJO0FBQzVEOyIsCiAgIm5hbWVzIjogWyJmZW5jZSIsICJvdXQiLCAiZWRnZSIsICJQIiwgIm51bSIsICJzZXEiLCAicm93IiwgImlkIiwgIm91dCIsICJuYW1lIiwgIlAiLCAiYm94IiwgImlkIiwgImEiLCAieSIsICJuYW1lIiwgImNsYW1wIiwgIm5hbWUiLCAidyIsICJoIiwgImJveCIsICJyYXciLCAiY2xhbXAiLCAibmFtZSIsICJsYXllciIsICJpZCIsICJyYXciLCAib3V0IiwgIm51bSIsICJyYXciLCAib3V0IiwgImNsYW1wIiwgImlkIiwgImVkaXRzIiwgIm5hbWUiLCAiYXQiLCAic2hvdHMiLCAib3V0IiwgImVkaXRzIiwgImNsYW1wIiwgIkZPTlQiLCAib3V0IiwgInBhcmEiLCAibGl2ZSIsICJtZXRhIiwgInJlbmRlckZyYW1lIiwgInBhcmFtcyJdCn0K
